// SPDX-License-Identifier: AGPL-3.0-only
//! Reads of the whole monitor while its picture settles ([`Latest::settle`]).
//!
//! Windows Graphics Capture hands over a picture only when the screen
//! changes, and the handler drops the pictures that come while no device is
//! shown the screen. A virtual monitor just added is blank when its screen
//! starts, and Windows Explorer paints its wallpaper and taskbar 1–2 s later,
//! often before its device's receiver is shown the screen. Without another
//! change, the device would keep the blank picture. So once asked, the
//! monitor is read whole every [`EVERY`] until a read changed something,
//! the [`STILL_READS`] reads after it found the screen still and
//! [`AT_LEAST`] has passed, or for [`FOR`] at most.
//!
//! One still read was not enough after a window was minimized or restored:
//! the system's animation paused for longer than [`EVERY`], and what it drew
//! after, outside the areas it said changed, stayed on a device. A request
//! made as a window moves ([`Settle::asked_later`]) starts the reads once no
//! such request has come for [`EVERY`].
//!
//! [`Latest::settle`]: vitral_sender::screen::Latest::settle

use std::time::{Duration, Instant};

/// The longest a monitor is read again after a request: Windows Explorer can
/// take 1.5–2 s to paint a virtual monitor just added.
pub const FOR: Duration = Duration::from_secs(3);
/// How often the monitor is read while it settles: a read of a whole monitor
/// takes a few tens of milliseconds.
pub const EVERY: Duration = Duration::from_millis(250);
/// The reads in a row that must find the screen still for the reads to end.
pub const STILL_READS: u32 = 2;
/// The least time the monitor is read again after a request: longer than
/// the system's window animations with the pictures still queued after them.
pub const AT_LEAST: Duration = Duration::from_secs(1);

/// The reads of one capture while its picture settles.
#[derive(Debug, Default)]
pub struct Settle {
    /// The last requests seen ([`vitral_sender::screen::Latest::settles`],
    /// [`vitral_sender::screen::Latest::settles_later`]).
    seen: u64,
    seen_later: u64,
    /// When the last request came, and when its reads end at the latest,
    /// kept once they ended.
    since: Option<Instant>,
    limit: Option<Instant>,
    /// When the reads end at the latest, while they go on.
    until: Option<Instant>,
    /// When the next read is due.
    next: Option<Instant>,
    /// A read since the request changed the picture.
    changed: bool,
    /// The reads in a row that found the picture still.
    still: u32,
}

impl Settle {
    /// Takes the request count `asked` at `now`: a new request starts reads,
    /// the first at once; while reads go on, the next stays when it was due,
    /// so that requests in a row do not read the monitor more often than
    /// every [`EVERY`].
    pub fn asked(&mut self, asked: u64, now: Instant) {
        if asked == self.seen {
            return;
        }
        self.seen = asked;
        let next = self.next.unwrap_or(now);
        self.begin(now, next);
    }

    /// Takes the count `asked` of requests to read once still, at `now`: a
    /// new one starts reads [`EVERY`] from now, and puts off a read already
    /// due until then.
    pub fn asked_later(&mut self, asked: u64, now: Instant) {
        if asked == self.seen_later {
            return;
        }
        self.seen_later = asked;
        self.begin(now, now + EVERY);
    }

    /// True if `asked` and `asked_later` hold a request not taken yet.
    pub fn waits(&self, asked: u64, asked_later: u64) -> bool {
        (asked, asked_later) != (self.seen, self.seen_later)
    }

    fn begin(&mut self, now: Instant, next: Instant) {
        (self.since, self.limit) = (Some(now), Some(now + FOR));
        (self.until, self.next) = (self.limit, Some(next));
        (self.changed, self.still) = (false, 0);
    }

    /// A picture came at `now` while the monitor was read: the screen was
    /// not still. If the reads ended with that read, they go on, within the
    /// time of their request. Returns whether a read follows.
    pub fn disturbed(&mut self, now: Instant) -> bool {
        self.still = 0;
        if self.next.is_none() && self.limit.is_some_and(|limit| now < limit) {
            (self.until, self.next) = (self.limit, Some(now + EVERY));
        }
        self.next.is_some()
    }

    /// When the next read is due, if reads are going on.
    pub fn due(&self) -> Option<Instant> {
        self.next
    }

    /// Whether a read is due at `now`.
    pub fn is_due(&self, now: Instant) -> bool {
        self.next.is_some_and(|at| at <= now)
    }

    /// Whether a read since the last request changed the picture.
    pub fn changed(&self) -> bool {
        self.changed
    }

    /// True when the settle window has reached its final read at `now`.
    pub fn last_try(&self, now: Instant) -> bool {
        self.until.is_none_or(|until| now >= until)
    }

    /// A read at `now` found the picture `changed` or not: plans the next.
    pub fn read(&mut self, changed: bool, now: Instant) {
        let over = self.last_try(now);
        self.changed |= changed;
        self.still = if changed { 0 } else { self.still + 1 };
        let long_enough = self
            .since
            .is_some_and(|since| now.saturating_duration_since(since) >= AT_LEAST);
        // Changed, then still for long enough: the system has drawn the
        // monitor.
        if over || (self.changed && self.still >= STILL_READS && long_enough) {
            (self.until, self.next) = (None, None);
            return;
        }
        self.next = Some(now + EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_read_before_a_request() {
        let mut s = Settle::default();
        s.asked(0, Instant::now());
        assert_eq!(s.due(), None);
    }

    #[test]
    fn a_request_reads_at_once_then_every_while_still() {
        let start = Instant::now();
        let mut s = Settle::default();
        s.asked(1, start);
        assert!(s.is_due(start));
        let mut now = start;
        let mut reads = 0;
        while let Some(at) = s.due() {
            now = at;
            assert!(s.is_due(now));
            s.read(false, now);
            reads += 1;
        }
        // A still screen is read for the whole window, then no more.
        assert_eq!(reads, (FOR.as_millis() / EVERY.as_millis()) as u32 + 1);
        assert!(now >= start + FOR);
        // The same request again starts nothing.
        s.asked(1, now);
        assert_eq!(s.due(), None);
    }

    #[test]
    fn the_desktop_painted_late_ends_the_reads_once_still() {
        let start = Instant::now();
        let mut s = Settle::default();
        s.asked(1, start);
        // Blank, blank, then the wallpaper, then the taskbar, then still
        // twice.
        let found = [false, false, true, true, false, false];
        let mut now = start;
        for (i, &changed) in found.iter().enumerate() {
            let at = s.due().expect("reads go on");
            assert!(at >= now);
            now = at;
            s.read(changed, now);
            if i + 1 < found.len() {
                assert_eq!(s.due(), Some(now + EVERY));
            }
        }
        assert_eq!(s.due(), None);
    }

    #[test]
    fn a_change_between_still_reads_starts_the_count_again() {
        let start = Instant::now();
        let mut s = Settle::default();
        s.asked(1, start);
        // Changed, still, changed again as the animation went on, then
        // still twice, past a second.
        let mut now = start;
        for changed in [true, false, true, false] {
            s.read(changed, now);
            now += EVERY;
        }
        assert_eq!(s.due(), Some(now), "one still read after the last change");
        s.read(false, now);
        assert_eq!(s.due(), None);
    }

    #[test]
    fn requests_as_a_window_moves_read_once_it_stopped_and_no_more_often() {
        let start = Instant::now();
        let mut s = Settle::default();
        // Dragged for 300 ms, a request every 16 ms: no read meanwhile.
        let step = Duration::from_millis(16);
        let mut now = start;
        for n in 1..=20 {
            s.asked_later(n, now);
            assert!(!s.is_due(now));
            assert!(s.waits(0, n + 1) && !s.waits(0, n));
            now += step;
        }
        let last = now - step;
        assert_eq!(s.due(), Some(last + EVERY));
        // Windows minimized one after another: the first read at once, the
        // next ones every EVERY at most.
        let mut s = Settle::default();
        s.asked(1, start);
        assert!(s.is_due(start));
        s.read(true, start);
        s.asked(2, start + step);
        assert_eq!(s.due(), Some(start + EVERY));
    }

    #[test]
    fn a_picture_that_came_during_the_last_read_has_the_monitor_read_again() {
        let start = Instant::now();
        let mut s = Settle::default();
        s.asked(1, start);
        let mut now = start;
        for changed in [true, false, false, false, false] {
            s.read(changed, now);
            now += EVERY;
        }
        assert_eq!(s.due(), None, "changed, then still past a second");
        // A picture arrived while that last read was made.
        assert!(s.disturbed(now));
        assert_eq!(s.due(), Some(now + EVERY));
        s.read(false, now + EVERY);
        s.read(false, now + EVERY * 2);
        assert_eq!(s.due(), None);
        // Past the time of the request, nothing starts again.
        assert!(!s.disturbed(start + FOR));
        assert_eq!(s.due(), None);
    }

    #[test]
    fn a_new_request_starts_again() {
        let start = Instant::now();
        let mut s = Settle::default();
        s.asked(1, start);
        s.read(true, start);
        // One still read does not end them, nor two within a second.
        s.read(false, start + EVERY);
        assert_eq!(s.due(), Some(start + EVERY * 2));
        s.read(false, start + EVERY * 2);
        assert_eq!(s.due(), Some(start + EVERY * 3));
        s.read(false, start + EVERY * 3);
        s.read(false, start + AT_LEAST);
        assert_eq!(s.due(), None);
        // A mode change later: read again, at once.
        let later = start + Duration::from_secs(10);
        s.asked(2, later);
        assert!(s.is_due(later));
        s.read(false, later);
        assert_eq!(s.due(), Some(later + EVERY));
    }

    #[test]
    fn last_try_is_false_until_the_settle_window_ends() {
        let start = Instant::now();
        let mut s = Settle::default();
        assert!(s.last_try(start), "idle settle has no window left");
        s.asked(1, start);
        assert!(!s.last_try(start));
        assert!(!s.last_try(start + FOR - Duration::from_millis(1)));
        assert!(s.last_try(start + FOR));
    }
}
