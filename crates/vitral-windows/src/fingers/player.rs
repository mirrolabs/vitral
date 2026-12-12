// SPDX-License-Identifier: AGPL-3.0-only
//! When a receiver's fingers are played, as a touch screen plays them.
//! Windows takes a contact as its documentation for touch injection
//! describes one: down (`INRANGE | INCONTACT | DOWN`), then updated
//! (`INRANGE | INCONTACT | UPDATE`) at least every [`HELD_EVERY`] while it
//! stays, then up (`UP`) where the last update left it, under the same
//! identifier. A contact that lifts with no update since it touched, or
//! that is not heard of for a while, is not one Windows plays as a touch
//! screen's, and programs may never see it. So a quick tap, even one whose
//! down and up arrive together, is played as a tap at least
//! [`SHORTEST`] long, held once ([`FIRST_UPDATE`]) before it lifts; a
//! finger held still is said to be there again every [`HELD_EVERY`],
//! counted from the last frame played, whatever else arrives meanwhile.
//! A frame refused as too close to the one before ([`super::NOT_READY`])
//! is played again; any other refusal takes every finger away, and touch
//! injection starts again. What happens goes to the log ([`Report`]).

use std::time::{Duration, Instant};

use vitral_proto::touch;

use super::report::Report;
use super::{Contact, Fingers, Phase, NOT_READY};
use crate::input::Area;

/// How often fingers that touch are said to be there, at most: Windows
/// takes a contact not heard of for about 100 ms as gone.
pub const HELD_EVERY: Duration = Duration::from_millis(50);
/// The earliest a finger is said to be there again after it touched, before
/// it may lift.
pub const FIRST_UPDATE: Duration = Duration::from_millis(16);
/// The shortest a finger touches, from down to up.
pub const SHORTEST: Duration = Duration::from_millis(40);
/// The least time between two frames of one finger.
const FRAME_GAP: Duration = Duration::from_millis(2);
/// How many times a frame refused as too close to the last is played again,
/// a millisecond apart.
const NOT_READY_TRIES: u32 = 5;

/// Where frames go: the desktop, or a test's record of them.
pub trait TouchTarget {
    /// Plays a frame; the system's error code if it refused it.
    fn play_frame(&mut self, frame: &[Contact]) -> Result<(), u32>;
    /// Starts touch injection again after a refusal; false if it could not.
    fn reinit_touch(&mut self) -> bool;
}

/// What time it is, and waiting.
pub trait Clock {
    fn now(&self) -> Instant;
    fn sleep(&mut self, duration: Duration);
}

/// The system's clock, which waits to the millisecond on Windows.
pub struct SystemClock {
    #[cfg(windows)]
    timer: vitral_win32::timer::HighResTimer,
}

impl SystemClock {
    pub fn new() -> Self {
        Self {
            #[cfg(windows)]
            timer: vitral_win32::timer::HighResTimer::new(),
        }
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&mut self, duration: Duration) {
        #[cfg(windows)]
        self.timer.sleep(duration);
        #[cfg(not(windows))]
        std::thread::sleep(duration);
    }
}

/// Plays the receiver's fingers on `T`, timed by `C`.
pub struct Player<T, C> {
    target: T,
    clock: C,
    fingers: Fingers,
    report: Report,
    /// When the last frame was played.
    last_frame: Option<Instant>,
}

impl<T: TouchTarget, C: Clock> Player<T, C> {
    pub fn new(target: T, clock: C) -> Self {
        let now = clock.now();
        Self {
            target,
            clock,
            fingers: Fingers::default(),
            report: Report::new(now),
            last_frame: None,
        }
    }

    /// True while no finger touches.
    pub fn is_empty(&self) -> bool {
        self.fingers.is_empty()
    }

    /// How many fingers touch.
    pub fn count(&self) -> usize {
        self.fingers.count()
    }

    /// The monitor the fingers touch, named `name`, at `area`: for the log.
    pub fn shown(&mut self, name: &str, area: Area) {
        self.report.shown(name, area);
    }

    /// What the log is to say since it was last asked.
    pub fn lines(&mut self) -> Vec<String> {
        self.report.take_lines()
    }

    /// How long until something is due: fingers said to be there again, or
    /// the log's summary; `None` when nothing is.
    pub fn wait(&self) -> Option<Duration> {
        let now = self.clock.now();
        let held = (!self.fingers.is_empty()).then(|| {
            self.last_frame.map_or(Duration::ZERO, |t| {
                (t + HELD_EVERY).saturating_duration_since(now)
            })
        });
        let summary = self.report.summary_due(now);
        match (held, summary) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Does what is due: says the fingers touching are still there once
    /// [`HELD_EVERY`] passed since the last frame, and the log's summary.
    /// False if Windows refused the fingers, which start again.
    pub fn tick(&mut self) -> bool {
        let now = self.clock.now();
        let mut ok = true;
        let due = self
            .last_frame
            .is_none_or(|t| now.saturating_duration_since(t) >= HELD_EVERY);
        if !self.fingers.is_empty() && due {
            let frame = self.fingers.held();
            if self.inject(&frame).is_err() {
                self.start_again();
                ok = false;
            }
        }
        self.report.tick(self.clock.now());
        ok
    }

    /// Plays the receiver's finger `theirs` doing `phase` at `at`, a pixel
    /// of the desktop inside the monitor shown, `size` pixels across. False
    /// if Windows refused it and the fingers start again; `nudge` places the
    /// pointer, to free a touch that the mouse holds back.
    pub fn event(
        &mut self,
        theirs: u32,
        phase: u8,
        at: (i32, i32),
        size: u32,
        nudge: &mut impl FnMut((i32, i32)),
    ) -> bool {
        let now = self.clock.now();
        self.report.heard(phase, now);
        let found = self.fingers.find(theirs);
        let ok = match (phase, found) {
            (touch::DOWN, found) => {
                if let Some(i) = found {
                    // Its up was lost: it lifts first, so that this down is
                    // one, not a move.
                    self.report
                        .say("a finger touched again without lifting; it lifts first");
                    if !self.lift(i, Phase::Up) {
                        return false;
                    }
                }
                self.down(theirs, at, size, nudge)
            }
            (touch::MOVE, Some(i)) => {
                self.fingers.moved(i, at, size);
                let frame = self.fingers.frame(i, Phase::Held);
                self.inject(&frame).is_ok() || self.start_again()
            }
            (touch::UP, Some(i)) => self.lift(i, Phase::Up),
            (touch::CANCEL, Some(i)) => self.lift(i, Phase::Cancel),
            (touch::MOVE | touch::UP | touch::CANCEL, None) => {
                self.report.stray(phase);
                true
            }
            // Decoding allows no other phase.
            _ => true,
        };
        self.report.tick(self.clock.now());
        ok
    }

    /// A finger touches; if Windows refuses, touch injection starts again
    /// and it touches again, then once more with the pointer placed there.
    fn down(
        &mut self,
        theirs: u32,
        at: (i32, i32),
        size: u32,
        nudge: &mut impl FnMut((i32, i32)),
    ) -> bool {
        for attempt in 0..3 {
            let Some(i) = self.fingers.touch(theirs, at, size, self.clock.now()) else {
                self.report.say("an eleventh finger is left out");
                return true;
            };
            let frame = self.fingers.frame(i, Phase::Down);
            if self.inject(&frame).is_ok() {
                return true;
            }
            // Tried again, it is not lost yet.
            let retrying = (attempt < 2).then_some(theirs);
            self.start_again_but(retrying);
            if attempt == 1 {
                // The mouse may hold the desktop on another monitor.
                nudge(at);
                let _ = self.target.reinit_touch();
            }
        }
        false
    }

    /// The finger at `index` lifts (`Up`) or is taken away (`Cancel`):
    /// held once and at least [`SHORTEST`] since it touched, if it was not.
    fn lift(&mut self, index: usize, phase: Phase) -> bool {
        let Some(&finger) = self.fingers.touching.get(index) else {
            return true;
        };
        if phase == Phase::Up && !finger.updated {
            self.wait_until(finger.down + FIRST_UPDATE);
            let frame = self.fingers.held();
            if self.inject(&frame).is_err() {
                return self.start_again();
            }
        }
        if phase == Phase::Up {
            let gap = self.last_frame.map(|t| t + FRAME_GAP);
            self.wait_until(gap.map_or(finger.down + SHORTEST, |g| g.max(finger.down + SHORTEST)));
        }
        let frame = self.fingers.frame(index, phase);
        if self.inject(&frame).is_err() {
            return self.start_again();
        }
        if let Some(gone) = self.fingers.remove(index) {
            self.report.lifted(&gone, phase, self.clock.now());
        }
        true
    }

    /// Plays `frame`, again while Windows says it came too close to the
    /// last; the error code if it refused it.
    fn inject(&mut self, frame: &[Contact]) -> Result<(), u32> {
        let mut tries = 0;
        loop {
            match self.target.play_frame(frame) {
                Ok(()) => {
                    self.fingers.played(frame);
                    let now = self.clock.now();
                    self.last_frame = Some(now);
                    self.report.played();
                    return Ok(());
                }
                Err(NOT_READY) if tries < NOT_READY_TRIES => {
                    tries += 1;
                    self.report.not_ready();
                    self.clock.sleep(Duration::from_millis(1));
                }
                Err(code) => {
                    self.report.refused(code, frame, self.clock.now());
                    return Err(code);
                }
            }
        }
    }

    /// Takes every finger away and starts touch injection again, after
    /// Windows refused a frame; always false, for the fingers start again.
    fn start_again(&mut self) -> bool {
        self.start_again_but(None)
    }

    /// [`Self::start_again`], the receiver's finger `retrying` not reported
    /// lost: it touches again.
    fn start_again_but(&mut self, retrying: Option<u32>) -> bool {
        let (gone, frame) = self.fingers.take_all();
        if !frame.is_empty() {
            let _ = self.target.play_frame(&frame);
        }
        let now = self.clock.now();
        for f in gone.iter().filter(|f| Some(f.theirs) != retrying) {
            self.report.lost(f, now);
        }
        let _ = self.target.reinit_touch();
        false
    }

    fn wait_until(&mut self, when: Instant) {
        let wait = when.saturating_duration_since(self.clock.now());
        if !wait.is_zero() {
            self.clock.sleep(wait);
        }
    }

    #[cfg(test)]
    pub(super) fn target(&self) -> &T {
        &self.target
    }

    #[cfg(test)]
    pub(super) fn target_mut(&mut self) -> &mut T {
        &mut self.target
    }

    #[cfg(test)]
    pub(super) fn clock_mut(&mut self) -> &mut C {
        &mut self.clock
    }
}
