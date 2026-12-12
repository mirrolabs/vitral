// SPDX-License-Identifier: AGPL-3.0-only
//! A receiver's input played on a Linux desktop (GNOME's remote desktop,
//! KWin's fake input, a wlroots virtual pointer) in a thread of its own.
//!
//! Input is queued as it comes off the link ([`Feed`],
//! [`crate::ConnectedReceiver::play_at_once`]),
//! or by the screen's thread ([`Played::deliver`]), so a frame being made
//! or sent never holds input back, and the desktop's answers never hold
//! the pictures back. The thread takes what waits in order. A pointer
//! motion takes the place of the motion that waits before it, and a
//! finger's move the place of that finger's move, as they are queued; a
//! finger's touch and lift are never merged or dropped. At most
//! [`MAX_WAITING`] messages wait ([`Refused::Full`]). What happens to
//! fingers goes to the log
//! ([`TouchLog`]). With nothing queued, the thread sleeps until a message
//! comes, or until the log or the desktop is due ([`Desktop::due`]).

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use vitral_proto::Message;

use crate::touch_log::TouchLog;
use crate::Result;

mod waiting;

use waiting::Waiting;
pub use waiting::{Refused, MAX_WAITING, RELEASE_ROOM};

/// Where the input thread plays input: the desktop.
pub trait Desktop: Send + 'static {
    /// Plays one input message on the desktop, and returns once the
    /// desktop took it, or as soon as it is sent where the desktop does
    /// not answer.
    fn play(&mut self, msg: Message) -> Result<()>;

    /// When the desktop has something to do though no input comes, such
    /// as the end of a scroll; `None` when it has nothing.
    fn due(&self) -> Option<Instant> {
        None
    }

    /// Does what is due at `now` ([`Desktop::due`]); called before each
    /// message is played, and when the thread wakes without one.
    fn tick(&mut self, _now: Instant) -> Result<()> {
        Ok(())
    }
}

/// The thread that plays input on the desktop, and how to reach it.
pub struct Played {
    to: Feed,
    thread: Option<JoinHandle<()>>,
}

/// Queues input for the input thread from any thread ([`Played::feed`]).
/// Once the thread stops, what is fed is refused.
#[derive(Clone)]
pub struct Feed(Arc<Shared>);

/// What waits, and what wakes the input thread when something comes.
struct Shared {
    waiting: Mutex<Waiting>,
    came: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Waiting> {
        crate::lock(&self.waiting)
    }
}

impl Feed {
    /// Queues `msg`, which came off the link at `heard`.
    pub fn deliver(&self, msg: Message, heard: Instant) -> std::result::Result<(), Refused> {
        self.0.lock().push((heard, msg))?;
        self.0.came.notify_one();
        Ok(())
    }

    /// Refuses what is fed from now on; the thread ends once it played
    /// what waits.
    fn close(&self) {
        self.0.lock().open = false;
        self.0.came.notify_one();
    }
}

impl Played {
    /// Starts playing input on `desktop`; `program` names the log's lines.
    pub fn start(program: &'static str, desktop: impl Desktop) -> Result<Self> {
        let shared = Arc::new(Shared {
            waiting: Mutex::new(Waiting::new()),
            came: Condvar::new(),
        });
        let to = Feed(Arc::clone(&shared));
        let thread = thread::Builder::new()
            .name("input".into())
            .spawn(move || play(program, desktop, &shared))?;
        Ok(Self {
            to,
            thread: Some(thread),
        })
    }

    /// Queues `msg`, which came off the link at `heard`.
    pub fn deliver(&self, msg: Message, heard: Instant) -> Result<()> {
        Ok(self.to.deliver(msg, heard)?)
    }

    /// A way to queue input from another thread: the one that takes a
    /// receiver's input off its link
    /// ([`crate::ConnectedReceiver::play_at_once`]).
    pub fn feed(&self) -> Feed {
        self.to.clone()
    }

    /// Plays what is queued, then ends the thread, which drops the
    /// desktop: what it holds is let go there.
    pub fn stop(&mut self) {
        self.to.close();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Played {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Plays what is queued in `shared` until the screen goes.
fn play(program: &'static str, mut desktop: impl Desktop, shared: &Shared) {
    // A refusal is said once a summary, the summary counting them all.
    let mut refusal_said = false;
    while let Some(next) = next(shared, &desktop) {
        if let Err(e) = desktop.tick(Instant::now()) {
            say!(program, "the desktop refused input: {e}");
        }
        if let Some((heard, msg)) = next {
            let finger = matches!(msg, Message::Touch { .. });
            let played = desktop.play(msg);
            if finger {
                shared
                    .lock()
                    .log
                    .sent(heard, Instant::now(), played.is_ok());
            }
            match played {
                Err(e) if finger && !refusal_said => {
                    refusal_said = true;
                    say!(program, "touch: the desktop refused a finger: {e}");
                }
                Err(e) if !finger => say!(program, "the desktop refused input: {e}"),
                _ => {}
            }
        }
        let line = shared.lock().log.tick(Instant::now());
        if let Some(line) = line {
            say!(program, "{line}");
            refusal_said = false;
        }
    }
}

/// Waits for the next message, or until the log or the desktop is due
/// (`Some(None)`); `None` once the thread stops and nothing waits.
fn next(shared: &Shared, desktop: &impl Desktop) -> Option<Option<crate::incoming::Heard>> {
    let mut waiting = shared.lock();
    while waiting.is_empty() && waiting.open {
        let Some(wait) = wait(&waiting.log, desktop, Instant::now()) else {
            waiting = shared
                .came
                .wait(waiting)
                .unwrap_or_else(PoisonError::into_inner);
            continue;
        };
        let (again, waited) = shared
            .came
            .wait_timeout(waiting, wait)
            .unwrap_or_else(PoisonError::into_inner);
        waiting = again;
        if waited.timed_out() {
            break;
        }
    }
    if waiting.is_empty() && !waiting.open {
        return None;
    }
    Some(waiting.pop())
}

/// How long the thread may sleep: until the log or the desktop is due, or
/// for as long as no message comes when neither is (`None`).
fn wait(log: &TouchLog, desktop: &impl Desktop, now: Instant) -> Option<Duration> {
    let own = desktop.due().map(|at| at.saturating_duration_since(now));
    match (log.due(now), own) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

#[cfg(test)]
mod tests;
