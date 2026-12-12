// SPDX-License-Identifier: AGPL-3.0-only
//! Saying goodbye when the program stops: before a sender run by Vitral's
//! application ends with its input, every screen it serves tells its
//! receivers that it stops ([`vitral_proto::goodbye::STOPPING`]) and closes
//! their links. A browser linked by WebTransport, over UDP, is told nothing
//! by a program that just ends, and would show the last picture until its
//! link timed out; told, it says at once that the computer stopped sharing,
//! and waits for it.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

use vitral_proto::Message;
use vitral_transport::MessageWriter;

use crate::ConnectedReceiver;

/// The program is stopping: screens say goodbye.
static STOPPING: AtomicBool = AtomicBool::new(false);
/// Screens serving, and screens that said goodbye.
static SERVING: AtomicUsize = AtomicUsize::new(0);
static DONE: AtomicUsize = AtomicUsize::new(0);
/// How long the program waits for its screens to say goodbye.
const WAITS: Duration = Duration::from_millis(500);
/// Brief pause after screens queue `Goodbye` and `close()` so async QUIC/WebTransport
/// writers flush the packet onto the socket before `std::process::exit(0)`.
const FLUSH_WAIT: Duration = Duration::from_millis(150);

/// A screen starts serving: it is waited for when the program stops.
pub fn serving() {
    static ASKED: OnceLock<()> = OnceLock::new();
    ASKED.get_or_init(|| crate::stdin::goodbye_at_exit(stop));
    SERVING.fetch_add(1, Ordering::SeqCst);
}

/// True once the program is stopping: the screen says goodbye with
/// [`ConnectedReceiver::stop`] and then [`said_goodbye`].
pub fn stopping() -> bool {
    STOPPING.load(Ordering::SeqCst)
}

/// A screen said goodbye to its receivers, and serves no more.
pub fn said_goodbye() {
    DONE.fetch_add(1, Ordering::SeqCst);
}

/// Asks the screens to say goodbye, and waits for them a little.
fn stop() {
    STOPPING.store(true, Ordering::SeqCst);
    let serving = SERVING.load(Ordering::SeqCst);
    let started = Instant::now();
    while DONE.load(Ordering::SeqCst) < serving && started.elapsed() < WAITS {
        thread::sleep(Duration::from_millis(10));
    }
    if serving > 0 {
        thread::sleep(FLUSH_WAIT);
    }
}

impl ConnectedReceiver {
    /// Tells the receiver that the sender stops, closes its link and lets
    /// go of what it held, through `deliver`.
    pub fn stop(mut self, deliver: &mut dyn FnMut(Message)) {
        let bye = Message::Goodbye {
            reason: vitral_proto::goodbye::STOPPING,
        };
        let _ = self.writer.send(&bye).and_then(|_| self.writer.close());
        self.release_held(deliver);
    }
}
