// SPDX-License-Identifier: AGPL-3.0-only
//! Reads of the whole monitor once its picture stopped changing.
//!
//! Windows Graphics Capture hands over a picture only for a change the
//! system says, and the system does not say every change: the strip of a
//! taskbar and of the shadow above it changed whole some 2 s after a window
//! was minimized or the taskbar was drawn again, with no picture handed
//! over. A picture compared whole finds such a change (`graphics.rs`),
//! but only when a picture comes, and none comes on a still screen: the
//! band stayed on a device until the next change. The reads while the
//! picture settles ([`super::settle`]) end a second after a window was
//! rearranged, and are not asked at all when only the taskbar changed.
//!
//! So once no picture was recorded for [`QUIET`], the monitor is read
//! whole, then every [`EVERY`] until [`FOR`] after its last change, and
//! only what differs from the picture recorded goes to the devices. A
//! picture recorded meanwhile, or a read that found a change, starts the
//! quiet time again: the reads run only while the screen is still.
//!
//! While the screen moves or a film plays, nothing is read. A read holds
//! the lock the capture's handler takes for each picture
//! ([`super::flush`]), for the 10 to 40 ms it lasts: made between the
//! pictures of a film, it held the next one back. Pictures that come at
//! least every [`QUIET`], four a second, put every read off.

use std::time::{Duration, Instant};

/// How long no picture is recorded before the monitor is read: longer
/// than the gap between two pictures of any motion, of a film at 10
/// pictures a second or of a window's animation.
pub const QUIET: Duration = Duration::from_millis(250);
/// How often the still monitor is read after that: a read of a whole
/// monitor takes a few tens of milliseconds, a twentieth of the time at
/// most.
pub const EVERY: Duration = Duration::from_millis(500);
/// How long after its last change the monitor is read: the system changed
/// the strip above a taskbar up to 2.5 s after the last picture it handed
/// over.
pub const FOR: Duration = Duration::from_secs(4);

/// The reads of one capture once its picture stopped changing.
#[derive(Debug, Default)]
pub struct Audit {
    /// The count of pictures recorded with a change when last looked at
    /// ([`vitral_sender::screen::Latest::pictures`]).
    seen: u64,
    /// When the reads end, and when the next one is due.
    until: Option<Instant>,
    next: Option<Instant>,
}

impl Audit {
    /// Takes the count `pictures` of pictures recorded with a change, at
    /// `now`: a new picture puts the reads off, the next [`QUIET`] from
    /// now at the earliest.
    pub fn recorded(&mut self, pictures: u64, now: Instant) {
        if pictures == self.seen {
            return;
        }
        self.seen = pictures;
        (self.until, self.next) = (Some(now + FOR), Some(now + QUIET));
    }

    /// Puts the next read off to [`EVERY`] from `now` at the earliest:
    /// another read of the whole monitor was just made, or is planned.
    pub fn put_off(&mut self, now: Instant) {
        if let Some(next) = &mut self.next {
            *next = (*next).max(now + EVERY);
        }
    }

    /// No device is shown the screen: nothing is read until a picture is
    /// recorded again.
    pub fn rest(&mut self) {
        (self.until, self.next) = (None, None);
    }

    /// When the next read is due, if reads are going on.
    pub fn due(&self) -> Option<Instant> {
        self.next
    }

    /// Whether a read is due at `now`.
    pub fn is_due(&self, now: Instant) -> bool {
        self.next.is_some_and(|at| at <= now)
    }

    /// A read at `now` left the count of pictures at `pictures`: plans the
    /// next. A read that found a change starts the quiet time again; one
    /// that found none is followed by another [`EVERY`] later, until
    /// [`FOR`] has passed since the last change. Returns whether the read
    /// found a change.
    pub fn read(&mut self, pictures: u64, now: Instant) -> bool {
        if pictures != self.seen {
            self.recorded(pictures, now);
            return true;
        }
        let next = now + EVERY;
        self.next = self
            .until
            .is_some_and(|until| next <= until)
            .then_some(next);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::super::settle::{self, Settle};
    use super::*;

    #[test]
    fn nothing_is_read_before_a_picture_or_while_no_device_is_shown() {
        let start = Instant::now();
        let mut a = Audit::default();
        a.recorded(0, start);
        assert_eq!(a.due(), None);
        a.recorded(1, start);
        assert_eq!(a.due(), Some(start + QUIET));
        a.rest();
        assert_eq!(a.due(), None);
        // The same count again starts nothing; a new picture does.
        a.recorded(1, start);
        assert_eq!(a.due(), None);
        a.recorded(2, start);
        assert!(!a.is_due(start + QUIET - Duration::from_millis(1)));
        assert!(a.is_due(start + QUIET));
    }

    #[test]
    fn a_still_screen_is_read_for_a_while_after_its_last_picture_then_no_more() {
        let start = Instant::now();
        let mut a = Audit::default();
        a.recorded(1, start);
        let (mut reads, mut now) = (0, start);
        while let Some(at) = a.due() {
            now = at;
            assert!(!a.read(1, now));
            reads += 1;
        }
        // The first once the screen was quiet, then one every [`EVERY`].
        assert_eq!(reads, (FOR.as_millis() / EVERY.as_millis()) as u32);
        assert_eq!(now, start + QUIET + FOR - EVERY);
    }

    #[test]
    fn pictures_that_keep_coming_put_the_read_off() {
        let start = Instant::now();
        let mut a = Audit::default();
        // A film: a picture every 16 ms for two seconds, no read meanwhile.
        let step = Duration::from_millis(16);
        let mut now = start;
        for n in 1..=125 {
            a.recorded(n, now);
            assert!(!a.is_due(now));
            now += step;
        }
        let last = now - step;
        assert_eq!(a.due(), Some(last + QUIET));
        // Another read of the whole monitor puts it off as well.
        a.put_off(last + QUIET);
        assert_eq!(a.due(), Some(last + QUIET + EVERY));
    }

    #[test]
    fn a_read_that_found_a_change_starts_the_reads_again() {
        let start = Instant::now();
        let mut a = Audit::default();
        a.recorded(1, start);
        let late = start + FOR;
        assert!(a.read(2, late));
        assert_eq!(a.due(), Some(late + QUIET));
        assert!(!a.read(2, late + QUIET));
        assert_eq!(a.due(), Some(late + QUIET + EVERY));
    }

    #[test]
    fn a_change_never_handed_over_after_the_settle_reads_ended_is_read() {
        // A window is minimized: its animation's pictures come for 300 ms,
        // and the reads asked for it find a change, then the screen still.
        let start = Instant::now();
        let (mut s, mut a) = (Settle::default(), Audit::default());
        let mut pictures = 1;
        s.asked(1, start);
        a.recorded(pictures, start);
        let mut now = start;
        for changed in [true, true, false, false, false] {
            s.read(changed, now);
            pictures += u64::from(changed);
            a.recorded(pictures, now);
            a.put_off(now);
            now += settle::EVERY;
        }
        // Those reads ended a second after the request, and no picture
        // comes to start them again.
        assert_eq!(s.due(), None);
        // The system changes the strip above the taskbar 2 s after the
        // window left, and hands no picture over: the reads of the still
        // screen find the strip half a second later at most.
        let strip = start + Duration::from_secs(2);
        let mut found = None;
        while let Some(at) = a.due() {
            if a.read(pictures + u64::from(at >= strip), at) {
                found = Some(at);
                break;
            }
        }
        let found = found.expect("the strip is read");
        assert!(found < strip + EVERY, "read {:?} late", found - strip);
        // Read again after it, until the screen is still for long.
        assert_eq!(a.due(), Some(found + QUIET));
    }

    /// The reads made in `length` of pictures recorded every `gap`, by a
    /// thread that looks as the capture's does: when a read is due, and
    /// every `poll` at least ([`super::super::flush`]). Then the time from
    /// the last picture to the first read after it.
    fn reads_while(gap: Duration, length: Duration, poll: Duration) -> (u32, Duration) {
        let start = Instant::now();
        let mut a = Audit::default();
        let (mut reads, mut now) = (0, start);
        let last = start + gap * (length.as_millis() / gap.as_millis()) as u32;
        loop {
            // A picture is recorded every `gap` until `last`.
            let past = now.min(last).duration_since(start);
            let pictures = 1 + (past.as_millis() / gap.as_millis()) as u64;
            a.recorded(pictures, now);
            if a.is_due(now) {
                if now > last {
                    return (reads, now - last);
                }
                reads += 1;
                a.read(pictures, now);
            }
            let wait = a.due().map_or(poll, |at| (at - now).min(poll));
            now += wait.max(Duration::from_millis(1));
        }
    }

    #[test]
    fn nothing_is_read_while_a_film_plays_or_the_screen_moves() {
        let poll = Duration::from_millis(100);
        // A film at 60, 30, 24 and 10 pictures a second, a slow animation
        // at 5, and pictures exactly [`QUIET`] apart, for ten seconds.
        for gap in [16, 33, 41, 100, 200, 250] {
            let gap = Duration::from_millis(gap);
            let (reads, after) = reads_while(gap, Duration::from_secs(10), poll);
            assert_eq!(reads, 0, "a picture every {gap:?}");
            // Once it stops, the still screen is read: the thread saw the
            // last picture up to a look after it came.
            assert!(
                after >= QUIET && after <= QUIET + poll,
                "{gap:?}: {after:?}"
            );
        }
        // Pictures further apart than that leave the screen still between
        // them: it is read then, once a picture.
        let (reads, _) = reads_while(Duration::from_millis(600), Duration::from_secs(6), poll);
        assert_eq!(reads, 10);
    }
}
