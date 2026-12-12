// SPDX-License-Identifier: AGPL-3.0-only
//! A receiver's input played as soon as it comes off the link, whatever the
//! screen's thread is doing: a frame being coded as video takes it 15 to
//! 30 ms, which input would otherwise wait out.
//!
//! A thread of the receiver's own stands between its link and the screen's
//! thread. It checks each input message through the engine's
//! [`InputGate`], as the screen's thread would, and queues what passes on
//! the input thread ([`Feed`]). Every message still goes on to the screen's
//! thread, marked with what became of it ([`Fate`]), which acts on it as
//! before: acknowledgements, requests, the timing of the link's liveness,
//! where the hand acts for pacing and focus. Input the gate refuses ends the
//! link there with the error the screen's thread would have said, and
//! nothing that comes after it is played.
//!
//! Input waits for the screen's thread, as before, while the gate is shut
//! (input not negotiated, as for a link that only views, or no output yet),
//! and while the screen's thread has not yet taken input that waited or a
//! message that may change what the gate passes (`Features`) or end the
//! link: anything but an acknowledgement of a frame sent or a check that
//! was negotiated ([`Pass::accepted`]). Input is then played in the order it
//! came, and none that came after a message that ended the link. As soon
//! as the screen's thread finds that the link ends, and before what the
//! receiver holds is released, the gate closes ([`Tap::close`]), so nothing
//! is played after.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use vitral_engine::InputGate;
use vitral_proto::{caps, Message};

use crate::incoming::Heard;
use crate::played::{Feed, Refused};
use crate::{ConnectedReceiver, Result, Waker};

/// How often the thread looks whether its receiver went, while the link
/// is quiet.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// What became of a message before the screen's thread took it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fate {
    /// Nothing: the screen's thread acts on it, and accepts it.
    Waits,
    /// Nothing, and input that comes after it waits until the screen's
    /// thread took it ([`Tap::taken`]); if that ends the link, it never
    /// plays.
    Holds,
    /// Input the gate passed and queued on the input thread.
    Played,
    /// Input the gate refused, or that the input thread had no room for,
    /// with why: the link ends there.
    Refused(String),
}

/// A message of the receiver on its way to the screen's thread.
pub(crate) struct Came {
    pub heard: Heard,
    pub fate: Fate,
}

impl Came {
    /// `msg`, which comes off the link now.
    pub fn now(msg: Message) -> Self {
        Self {
            heard: (Instant::now(), msg),
            fate: Fate::Waits,
        }
    }
}

/// What the receiver's thread and the screen's share.
struct Shared {
    /// Messages that hold input back, not yet taken by the screen's thread.
    holding: AtomicUsize,
    /// Whether input may still be played; false once the receiver goes.
    /// Held while a message is checked and queued, so that closing waits
    /// for the one being played.
    open: Mutex<bool>,
}

/// The screen's side of the thread that plays a receiver's input at once.
pub(crate) struct Tap {
    shared: Arc<Shared>,
}

impl Tap {
    /// The screen's thread took `n` messages that held input back.
    pub fn taken(&self, n: usize) {
        if n > 0 {
            self.shared.holding.fetch_sub(n, Ordering::SeqCst);
        }
    }

    /// Plays nothing more; returns once the message being played, if any,
    /// is queued.
    pub fn close(&self) {
        *self
            .shared
            .open
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = false;
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        self.close();
    }
}

impl ConnectedReceiver {
    /// Plays the receiver's input through `feed` as soon as it comes off
    /// the link, from a thread of its own; `program` names the log's lines.
    pub fn play_at_once(&mut self, feed: Feed, program: &'static str) -> Result<()> {
        let (to, from) = mpsc::sync_channel(1024);
        let link = std::mem::replace(&mut self.incoming, from);
        let gate = self.engine.input_gate();
        match start(link, to, gate, feed, (program, Arc::clone(&self.wake))) {
            Ok(tap) => self.tap = Some(tap),
            Err((link, e)) => {
                self.incoming = link;
                return Err(e.into());
            }
        }
        Ok(())
    }

    /// Plays no more of the receiver's input as it comes off the link, as
    /// soon as its link is found to end; returns once what was being
    /// played, if anything, is queued.
    pub(crate) fn stop_input(&self) {
        if let Some(tap) = &self.tap {
            tap.close();
        }
    }
}

/// Starts the thread that takes what comes on `link`, plays the input that
/// `gate` passes through `feed`, and sends everything on `to`, waking the
/// screen's thread through `wake`; `program` names the log's lines. Gives
/// `link` back if the thread cannot start.
fn start(
    link: mpsc::Receiver<Came>,
    to: mpsc::SyncSender<Came>,
    gate: InputGate,
    feed: Feed,
    (program, wake): (&'static str, Waker),
) -> std::result::Result<Tap, (mpsc::Receiver<Came>, std::io::Error)> {
    let shared = Arc::new(Shared {
        holding: AtomicUsize::new(0),
        open: Mutex::new(true),
    });
    let mut pass = Pass {
        gate,
        shared: Arc::clone(&shared),
        feed,
        program,
        refused: false,
    };
    let (give, back) = mpsc::channel();
    let spawned = thread::Builder::new()
        .name("input-at-once".into())
        .spawn(move || {
            if let Ok(link) = back.recv() {
                pass.run(&link, &to, &wake);
            }
        });
    match spawned {
        Ok(_) => {
            let _ = give.send(link);
            Ok(Tap { shared })
        }
        Err(e) => Err((link, e)),
    }
}

/// The receiver's side: what checks and plays its input.
struct Pass {
    gate: InputGate,
    shared: Arc<Shared>,
    feed: Feed,
    program: &'static str,
    /// Whether input was refused: the link ends, and nothing more plays.
    refused: bool,
}

impl Pass {
    /// Passes what comes on `link` to `to` until either ends, or the
    /// receiver goes.
    fn run(&mut self, link: &mpsc::Receiver<Came>, to: &mpsc::SyncSender<Came>, wake: &Waker) {
        loop {
            let came = match link.recv_timeout(LOOK_EVERY) {
                Ok(came) => self.pass(came),
                Err(mpsc::RecvTimeoutError::Timeout) if self.is_open() => continue,
                Err(_) => break,
            };
            if to.send(came).is_err() {
                break;
            }
            wake();
        }
        wake();
    }

    fn is_open(&self) -> bool {
        *self
            .shared
            .open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Plays `came` if it is input the gate passes and nothing holds it
    /// back, and says what became of it.
    fn pass(&mut self, mut came: Came) -> Came {
        let (heard, msg) = (came.heard.0, &came.heard.1);
        let holds = |shared: &Shared| {
            shared.holding.fetch_add(1, Ordering::SeqCst);
            Fate::Holds
        };
        came.fate = if !msg.is_input() {
            if self.accepted(msg) {
                Fate::Waits
            } else {
                holds(&self.shared)
            }
        } else {
            let open = self
                .shared
                .open
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let held_back = self.shared.holding.load(Ordering::SeqCst) > 0;
            if !*open || self.refused || held_back || !self.gate.open() {
                holds(&self.shared)
            } else if let Err(e) = self.gate.check(msg) {
                self.refused = true;
                Fate::Refused(e.to_string())
            } else {
                match self.feed.deliver(msg.clone(), heard) {
                    Err(e @ Refused::Full) => {
                        self.refused = true;
                        Fate::Refused(e.to_string())
                    }
                    Err(e @ Refused::Stopped) => {
                        say!(self.program, "the desktop refused input: {e}");
                        Fate::Played
                    }
                    Ok(()) => Fate::Played,
                }
            }
        };
        came
    }

    /// Whether the screen's thread accepts `msg`, which is not input,
    /// whenever it takes it, so that input after it need not wait for it:
    /// an acknowledgement of a frame sent, or a check that was negotiated,
    /// which come all the time. Any other message may end the link there
    /// (one not negotiated, a second screen size, screens that changed),
    /// and input after it must not have played then.
    fn accepted(&self, msg: &Message) -> bool {
        match *msg {
            Message::Ack { output, seq, .. } => self.gate.acknowledges(output, seq),
            Message::Check { .. } => self.gate.negotiated().is_some_and(|n| n & caps::CHECK != 0),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests;
