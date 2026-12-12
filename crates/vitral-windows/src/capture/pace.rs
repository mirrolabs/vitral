// SPDX-License-Identifier: AGPL-3.0-only
//! Capture pacing: which of the pictures the system hands over are read,
//! and when a picture held back is read anyway.
//!
//! A picture that comes sooner than the capture interval after the last one
//! read is skipped: only the areas it changed are noted. The system hands
//! over a picture only when the screen changes, so if the skipped picture
//! was the last of a change, no later one would bring it. A skip therefore
//! arms one read, a whole interval after the skipped picture: a monitor
//! faster than the interval hands over its next picture before then, which
//! is read and disarms it, so a running animation is never read twice. The
//! read happens only when the screen went still right after a skip.
//!
//! A picture in which nothing changed counts for nothing ([`Pace::unread`]).
//! The system hands one over as the pointer moves, though the pointer is not
//! in the pictures: counted as a read, each made the next picture of a film
//! come too soon, skipped and read an interval late by the armed read, so a
//! film stuttered for as long as the pointer moved.

use std::time::{Duration, Instant};

/// What to do with a picture that arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrival {
    /// Read it.
    Read,
    /// Skip it: too soon after the last picture read.
    Skip,
}

/// When pictures were read, and the read armed by a skip.
#[derive(Debug, Default)]
pub struct Pace {
    /// When a picture was last read.
    last: Option<Instant>,
    /// When to read the screen if no picture comes before.
    flush_at: Option<Instant>,
    /// What `last` and `flush_at` were before the last picture that arrived
    /// was taken as read.
    before: Option<(Option<Instant>, Option<Instant>)>,
}

impl Pace {
    /// A picture arrived at `now`, with at most one read every `interval`.
    pub fn arrived(&mut self, now: Instant, interval: Duration) -> Arrival {
        if self
            .last
            .is_some_and(|t| now.saturating_duration_since(t) < interval)
        {
            self.flush_at = Some(now + interval);
            self.before = None;
            return Arrival::Skip;
        }
        let before = (self.last, self.flush_at);
        self.read(now);
        self.before = Some(before);
        Arrival::Read
    }

    /// Nothing changed in the picture [`Self::arrived`] last said to read,
    /// so nothing was read: the pictures that follow are paced as if it had
    /// not come, and a read it disarmed is armed again.
    pub fn unread(&mut self) {
        if let Some((last, flush_at)) = self.before.take() {
            self.last = last;
            self.flush_at = flush_at;
        }
    }

    /// When the armed read is due, if one is armed.
    pub fn flush_at(&self) -> Option<Instant> {
        self.flush_at
    }

    /// Whether the armed read is due at `now`: if so, it is taken (and
    /// counts as a read for the pacing of the next pictures).
    pub fn take_due(&mut self, now: Instant) -> bool {
        if self.flush_at.is_some_and(|at| at <= now) {
            self.read(now);
            return true;
        }
        false
    }

    /// Nothing skipped is to be read: no device is shown the screen, or
    /// nothing changed in the picture skipped.
    pub fn disarm(&mut self) {
        self.flush_at = None;
        self.before = None;
    }

    fn read(&mut self, now: Instant) {
        self.last = Some(now);
        self.flush_at = None;
        self.before = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTERVAL: Duration = Duration::from_micros(12_500);

    fn ms(start: Instant, ms: f64) -> Instant {
        start + Duration::from_secs_f64(ms / 1000.0)
    }

    #[test]
    fn the_first_picture_and_those_an_interval_apart_are_read() {
        let (start, mut pace) = (Instant::now(), Pace::default());
        assert_eq!(pace.arrived(start, INTERVAL), Arrival::Read);
        assert_eq!(pace.arrived(ms(start, 16.7), INTERVAL), Arrival::Read);
        assert_eq!(pace.flush_at(), None);
    }

    #[test]
    fn a_skipped_last_picture_is_read_once_after_an_interval() {
        // A 144 Hz monitor mirrored to a 60 Hz device: the change ends with
        // a picture that comes too soon, and the screen then goes still.
        let (start, mut pace) = (Instant::now(), Pace::default());
        assert_eq!(pace.arrived(start, INTERVAL), Arrival::Read);
        let skipped = ms(start, 6.9);
        assert_eq!(pace.arrived(skipped, INTERVAL), Arrival::Skip);
        assert_eq!(pace.flush_at(), Some(skipped + INTERVAL));
        assert!(!pace.take_due(ms(start, 19.0)));
        assert!(pace.take_due(skipped + INTERVAL));
        // Once only: nothing is armed after it.
        assert_eq!(pace.flush_at(), None);
        assert!(!pace.take_due(ms(start, 100.0)));
    }

    #[test]
    fn a_running_animation_never_reads_twice() {
        // Every other picture of a 144 Hz animation is skipped, and the one
        // after it, read, always comes before the armed read is due.
        let (start, mut pace) = (Instant::now(), Pace::default());
        let mut reads = 0;
        for frame in 0..144 {
            let at = ms(start, f64::from(frame) * 1000.0 / 144.0);
            assert!(!pace.take_due(at), "an armed read came due at {frame}");
            if pace.arrived(at, INTERVAL) == Arrival::Read {
                reads += 1;
            }
        }
        assert_eq!(reads, 72);
    }

    #[test]
    fn a_read_after_the_flush_is_paced_from_it() {
        let (start, mut pace) = (Instant::now(), Pace::default());
        pace.arrived(start, INTERVAL);
        pace.arrived(ms(start, 5.0), INTERVAL);
        assert!(pace.take_due(ms(start, 17.5)));
        assert_eq!(pace.arrived(ms(start, 20.0), INTERVAL), Arrival::Skip);
        assert_eq!(pace.arrived(ms(start, 30.0), INTERVAL), Arrival::Read);
    }

    #[test]
    fn a_picture_in_which_nothing_changed_takes_no_turn() {
        // A film at 60 a second, read every time; the pointer moves, and a
        // picture in which nothing changed comes 3 ms before each of the
        // film's.
        let (start, mut pace) = (Instant::now(), Pace::default());
        let mut reads = 0;
        for frame in 0..60 {
            let film = f64::from(frame) * 1000.0 / 60.0;
            if frame > 0 {
                assert_eq!(pace.arrived(ms(start, film - 3.0), INTERVAL), Arrival::Read);
                pace.unread();
            }
            if pace.arrived(ms(start, film), INTERVAL) == Arrival::Read {
                reads += 1;
            }
            assert_eq!(pace.flush_at(), None, "a read was armed at {frame}");
        }
        assert_eq!(reads, 60);
        // Counted as reads, they had every picture of the film skipped.
        let mut pace = Pace::default();
        pace.arrived(start, INTERVAL);
        assert_eq!(pace.arrived(ms(start, 13.7), INTERVAL), Arrival::Read);
        assert_eq!(pace.arrived(ms(start, 16.7), INTERVAL), Arrival::Skip);
    }

    #[test]
    fn a_picture_unread_arms_again_the_read_it_disarmed() {
        let (start, mut pace) = (Instant::now(), Pace::default());
        pace.arrived(start, INTERVAL);
        let skipped = ms(start, 5.0);
        assert_eq!(pace.arrived(skipped, INTERVAL), Arrival::Skip);
        assert_eq!(pace.arrived(ms(start, 14.0), INTERVAL), Arrival::Read);
        assert_eq!(pace.flush_at(), None);
        pace.unread();
        assert_eq!(pace.flush_at(), Some(skipped + INTERVAL));
        // Only the last picture can be unread, and only once.
        pace.unread();
        assert!(pace.take_due(skipped + INTERVAL));
        pace.unread();
        assert_eq!(pace.flush_at(), None);
    }

    #[test]
    fn disarming_drops_the_armed_read() {
        let (start, mut pace) = (Instant::now(), Pace::default());
        pace.arrived(start, INTERVAL);
        pace.arrived(ms(start, 5.0), INTERVAL);
        pace.disarm();
        assert!(!pace.take_due(ms(start, 100.0)));
    }
}
