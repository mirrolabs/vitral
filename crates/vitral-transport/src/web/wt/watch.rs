// SPDX-License-Identifier: AGPL-3.0-only
//! A watchdog of the WebTransport server's thread, and its log.
//!
//! One thread runs every link's QUIC, its reading and writing tasks and its
//! audio lane ([`super::start`]). A thread that stops running for a moment
//! stops every link both ways: the acknowledgements a page sent wait unread,
//! and the frames queued for a page wait unsent, while QUIC's own counters
//! still say a healthy network. A beat on that thread every [`BEAT`] tells
//! a thread of its own when the server's thread last ran; a pause longer
//! than [`STALLED`] is said in the log, with the task that was running.
//!
//! The server's thread never writes the log itself: a line written to a
//! standard error that a slow reader drains would hold every link. It
//! hands its lines to the watchdog's thread ([`Watch::say`]).

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::{mpsc, Arc};
use std::task::{Context, Poll};
use std::thread;
use std::time::{Duration, Instant};

/// How often the server's thread beats.
pub(super) const BEAT: Duration = Duration::from_millis(50);
/// How long the server's thread may go without a beat before the pause is
/// said: four beats, well below the 1.5 s after which a page gives a silent
/// link up.
pub(super) const STALLED: Duration = Duration::from_millis(200);
/// How often the watchdog's thread looks.
const LOOK: Duration = Duration::from_millis(50);

/// A task of the server's thread, named in the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Task {
    /// No task of this crate: QUIC's own, or the wait for the network.
    Other = 0,
    Accept,
    Read,
    Write,
    Lane,
    Beat,
}

impl Task {
    fn from_u8(n: u8) -> Self {
        match n {
            1 => Self::Accept,
            2 => Self::Read,
            3 => Self::Write,
            4 => Self::Lane,
            5 => Self::Beat,
            _ => Self::Other,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Other => "QUIC's own tasks or the wait for the network",
            Self::Accept => "a session being accepted",
            Self::Read => "a link's reading",
            Self::Write => "a link's writing",
            Self::Lane => "an audio lane",
            Self::Beat => "the beat",
        }
    }
}

/// What the server's thread and the watchdog share.
#[derive(Debug)]
pub(super) struct Watch {
    base: Instant,
    /// When the server's thread last beat, in ms since `base`.
    beat: AtomicU64,
    /// The task being polled now ([`Task`]).
    running: AtomicU8,
    /// Lines for the log, written by the watchdog's thread.
    lines: mpsc::Sender<String>,
}

impl Watch {
    /// A watch that has just seen a beat, whose lines go to `lines`.
    fn new(lines: mpsc::Sender<String>) -> Self {
        Self {
            base: Instant::now(),
            beat: AtomicU64::new(0),
            running: AtomicU8::new(Task::Other as u8),
            lines,
        }
    }

    fn ms(&self, at: Instant) -> u64 {
        at.saturating_duration_since(self.base).as_millis() as u64
    }

    /// The server's thread runs at `now`.
    pub(super) fn beat(&self, now: Instant) {
        self.beat.store(self.ms(now), Ordering::Relaxed);
    }

    /// How long before `now` the server's thread last beat.
    pub(super) fn since_beat(&self, now: Instant) -> Duration {
        let last = self.beat.load(Ordering::Relaxed);
        Duration::from_millis(self.ms(now).saturating_sub(last))
    }

    /// The task being polled now.
    fn running(&self) -> Task {
        Task::from_u8(self.running.load(Ordering::Relaxed))
    }

    /// Writes `line` in the log, from the watchdog's thread: never waits.
    pub(super) fn say(&self, line: String) {
        let _ = self.lines.send(line);
    }
}

/// The watchdog's own state: whether a pause is being said, since when.
#[derive(Debug, Default)]
pub(super) struct Looks {
    stalled: Option<(Duration, Task)>,
}

impl Looks {
    /// What to say at a look that found the server's thread last beat
    /// `since` ago, `task` running: a pause once it passes [`STALLED`],
    /// and its end with its length.
    pub(super) fn look(&mut self, since: Duration, task: Task) -> Option<String> {
        match self.stalled {
            None if since > STALLED => {
                self.stalled = Some((since, task));
                Some(format!(
                    "vitral: link: the WebTransport thread has not run for {} ms, in {}: \
                     every WebTransport link waits",
                    since.as_millis(),
                    task.name()
                ))
            }
            Some((longest, task)) if since <= STALLED => {
                self.stalled = None;
                Some(format!(
                    "vitral: link: the WebTransport thread runs again after at least {} ms, \
                     stopped in {}",
                    longest.as_millis(),
                    task.name()
                ))
            }
            Some((longest, task)) => {
                self.stalled = Some((longest.max(since), task));
                None
            }
            None => None,
        }
    }
}

/// Starts the watchdog's thread; the server's thread beats it with
/// [`beat`]. The thread ends when the returned watch is dropped everywhere.
pub(super) fn start() -> std::io::Result<Arc<Watch>> {
    let (lines, said) = mpsc::channel();
    let watch = Arc::new(Watch::new(lines));
    let watched = Arc::downgrade(&watch);
    watch.beat(Instant::now());
    thread::Builder::new()
        .name("webtransport-watch".into())
        .spawn(move || {
            let mut looks = Looks::default();
            loop {
                while let Ok(line) = said.try_recv() {
                    eprintln!("{line}");
                }
                let Some(watch) = watched.upgrade() else {
                    return;
                };
                let now = Instant::now();
                if let Some(line) = looks.look(watch.since_beat(now), watch.running()) {
                    eprintln!("{line}");
                }
                drop(watch);
                thread::sleep(LOOK);
            }
        })?;
    Ok(watch)
}

/// Beats `watch` every [`BEAT`] on the server's thread, for good.
pub(super) async fn beat(watch: Arc<Watch>) {
    let mut every = tokio::time::interval(BEAT);
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        watch.beat(Instant::now());
    }
}

/// `future`, which notes in `watch` that it is running while it is polled.
pub(super) fn named<F: Future>(watch: Arc<Watch>, task: Task, future: F) -> Named<F> {
    Named {
        watch,
        task,
        future: Box::pin(future),
    }
}

/// A future named in the watchdog's log ([`named`]).
pub(super) struct Named<F> {
    watch: Arc<Watch>,
    task: Task,
    future: Pin<Box<F>>,
}

impl<F: Future> Future for Named<F> {
    type Output = F::Output;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
        let before = self.watch.running.swap(self.task as u8, Ordering::Relaxed);
        let polled = self.future.as_mut().poll(cx);
        self.watch.running.store(before, Ordering::Relaxed);
        polled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pause_of_the_thread_is_said_once_with_its_task_and_its_end() {
        let ms = Duration::from_millis;
        let mut looks = Looks::default();
        assert_eq!(looks.look(ms(60), Task::Other), None);
        assert_eq!(looks.look(ms(200), Task::Read), None, "200 ms is no pause");
        let said = looks.look(ms(250), Task::Read).unwrap();
        assert!(
            said.contains("not run for 250 ms, in a link's reading"),
            "{said}"
        );
        assert_eq!(looks.look(ms(900), Task::Other), None, "said once");
        let end = looks.look(ms(10), Task::Other).unwrap();
        assert!(
            end.contains("runs again after at least 900 ms, stopped in a link's reading"),
            "{end}"
        );
        assert_eq!(looks.look(ms(10), Task::Other), None);
    }

    #[test]
    fn a_task_that_blocks_the_thread_is_seen_and_named() {
        let (lines, said) = mpsc::channel();
        let watch = Arc::new(Watch::new(lines));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let seen = {
            let watch = Arc::clone(&watch);
            thread::spawn(move || {
                // Looks as the watchdog's thread does, until it saw a pause.
                let mut looks = Looks::default();
                let until = Instant::now() + Duration::from_secs(5);
                while Instant::now() < until {
                    let since = watch.since_beat(Instant::now());
                    if let Some(line) = looks.look(since, watch.running()) {
                        return Some(line);
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                None
            })
        };
        runtime.block_on(async {
            tokio::spawn(beat(Arc::clone(&watch)));
            tokio::time::sleep(Duration::from_millis(120)).await;
            // A reading task that blocks its thread, as a synchronous wait
            // on the server's thread would.
            let blocking = async { thread::sleep(Duration::from_millis(600)) };
            named(Arc::clone(&watch), Task::Read, blocking).await;
        });
        let line = seen.join().unwrap().expect("the pause was not seen");
        assert!(line.contains("in a link's reading"), "{line}");
        assert_eq!(
            watch.running(),
            Task::Other,
            "no task runs once it returned"
        );
        watch.say("a line".into());
        assert_eq!(said.try_recv().unwrap(), "a line");
    }
}
