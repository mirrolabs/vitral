// SPDX-License-Identifier: AGPL-3.0-only
//! Motion on a steady screen ([`crate::video::VideoSettings::steady`]): what
//! starts video, and how long it plays.
//!
//! A menu's small animation, some 260 of a tablet's 4000 tiles at 10 to 15
//! pictures a second, was a burst at each picture and played in spells: the
//! video layer started and stopped every 0.5 to 1.3 s, and with it what
//! moves went as video or exactly. Each turn swapped the area between the
//! video's 4:2:0 picture and the exact one, and saturated icons beside it
//! pulsed. On a steady screen:
//!
//! 1. only a picture that changes [`STARTS_SHARE`] of the screen's tiles
//!    starts video, as a burst or as sustained motion; what changes less
//!    goes exactly while the link carries it, and as video once the link
//!    cannot ([`super::pressed`]);
//! 2. sustained motion that started plays for [`DWELL`] at least;
//! 3. sustained motion that stopped starts again within [`DWELL`] only for
//!    a picture that changes [`LARGE_SHARE`] of the tiles.
//!
//! On a screen whose windows confine the video to the window that moves
//! ([`Motion::confined`]), rules 1 and 3 do not apply: nothing beside that
//! window shows from the video, so a menu or a window that animates plays
//! as video again, step by step at the capture's rate, as it did before the
//! rules. Sent exactly, its 1 to 2.6 MB went at 15 to 30 pictures a second
//! and the animation lost its steps. Rule 2 still keeps it from turning on
//! and off.

use std::time::{Duration, Instant};

use super::Motion;

/// The share of the screen's tiles, as a divisor, that a picture must change
/// to start video on a steady screen: an eighth, a page or a film, not a menu.
pub(super) const STARTS_SHARE: usize = 8;
/// The share of the screen's tiles, as a divisor, that a picture must change
/// to start video again within [`DWELL`] of its stop: a quarter.
pub(super) const LARGE_SHARE: usize = 4;
/// How long sustained motion plays at least, and how long after it stopped
/// a smaller change does not start it again.
pub(super) const DWELL: Duration = Duration::from_secs(3);

impl Motion {
    /// The motion of a screen tuned for a link whose rate and round trip
    /// vary, if `steady`.
    pub fn steady(mut self, steady: bool) -> Self {
        self.steady = steady;
        self
    }

    /// The video shows only inside the window whose content moves, if
    /// `confined` ([`crate::screen::Serving::window_aware`]).
    pub fn confined(mut self, confined: bool) -> Self {
        self.confined = confined;
        self
    }

    /// True if a steady screen's rules 1 and 3 apply: steady, and not
    /// confined.
    pub(super) fn strict(&self) -> bool {
        self.steady && !self.confined
    }

    /// The fewest tiles a picture changes that starts video on a steady
    /// screen.
    pub(super) fn starts_least(&self) -> usize {
        ((self.columns * self.rows) as usize / STARTS_SHARE).max(1)
    }

    /// True if sustained motion that would stop at `now` plays on: a steady
    /// screen's started within [`DWELL`].
    pub(super) fn dwells(&self, now: Instant) -> bool {
        self.steady
            && self
                .started
                .is_some_and(|at| now.saturating_duration_since(at) < DWELL)
    }

    /// True if sustained motion that would start at `now` waits: a steady
    /// screen's stopped within [`DWELL`], and the latest picture changed less
    /// than [`LARGE_SHARE`] of the tiles.
    pub(super) fn rests(&self, now: Instant) -> bool {
        let large = ((self.columns * self.rows) as usize / LARGE_SHARE).max(1);
        self.strict()
            && self
                .stopped
                .is_some_and(|at| now.saturating_duration_since(at) < DWELL)
            && self.pictures.back().is_none_or(|p| p.tiles < large)
    }
}

#[cfg(test)]
mod tests {
    use super::super::TILE;
    use super::*;

    /// How many times video started and stopped over 10 s on a 2560 by
    /// 1600 screen, steady or not, where `area` (columns, rows of tiles)
    /// changes every `every`, for `spells.0` then still for `spells.1` by
    /// turns: as sustained motion, and as a burst too if `bursts`.
    fn starts(
        steady: (bool, bool),
        area: (u32, u32),
        every: Duration,
        spells: (Duration, Duration),
        bursts: bool,
    ) -> (u32, u32) {
        let (w, h) = (2560, 1600);
        let mut m = Motion::new(w, h).steady(steady.0).confined(steady.1);
        let start = Instant::now();
        let (mut started, mut stopped, mut was) = (0, 0, false);
        let mut changed = vec![None; h as usize];
        for row in changed.iter_mut().take((area.1 * TILE) as usize) {
            *row = Some((0, area.0 * TILE - 1));
        }
        let cycle = spells.0 + spells.1;
        let mut at = Duration::ZERO;
        while at < Duration::from_secs(10) {
            let now = start + at;
            if at.as_nanos() % cycle.as_nanos() < spells.0.as_nanos() {
                m.picture(now, &changed);
            }
            let video = m.playing(now) || bursts && m.burst(now);
            started += u32::from(video && !was);
            stopped += u32::from(!video && was);
            was = video;
            at += every;
        }
        (started, stopped)
    }

    #[test]
    fn a_small_animation_starts_no_video_on_a_steady_screen() {
        // 16 by 16 tiles of 80 by 50, a menu's animation, at 15 pictures a
        // second, now and then still.
        let run = |steady| {
            let spells = (Duration::from_millis(600), Duration::from_millis(600));
            starts(
                (steady, false),
                (16, 16),
                Duration::from_millis(66),
                spells,
                true,
            )
        };
        let (before, after) = (run(false), run(true));
        eprintln!("16 by 16 tiles: started, stopped {before:?}, steady {after:?}");
        assert!(before.0 > 1, "it started again and again: {before:?}");
        assert_eq!(after, (0, 0));
    }

    #[test]
    fn a_film_that_pauses_plays_on_between_spells() {
        // Half the screen at 30 pictures a second, still for 1.8 s now and
        // then: longer than motion outlives its last picture.
        let run = |steady| {
            let spells = (Duration::from_millis(1200), Duration::from_millis(1800));
            starts(
                (steady, false),
                (80, 25),
                Duration::from_millis(33),
                spells,
                false,
            )
        };
        let (before, after) = (run(false), run(true));
        eprintln!("80 by 25 tiles: started, stopped {before:?}, steady {after:?}");
        assert!(before.0 > 1, "{before:?}");
        assert!((1..before.0).contains(&after.0), "{after:?}");
    }

    #[test]
    fn a_window_animation_plays_as_video_once_each_time() {
        // A menu of 16 by 16 tiles opens: it animates at 30 pictures a
        // second for 300 ms, then stays still for 1.2 s, by turns, seven
        // times in 10 s. Strict, it never plays as video; confined to the
        // window that moves, it plays as video once each time it opens, no
        // more.
        let spells = (Duration::from_millis(300), Duration::from_millis(1200));
        let every = Duration::from_millis(33);
        let strict = starts((true, false), (16, 16), every, spells, true);
        let confined = starts((true, true), (16, 16), every, spells, true);
        eprintln!("menu opens: started, stopped: strict {strict:?}, confined {confined:?}");
        assert_eq!(strict, (0, 0));
        assert!((1..=7).contains(&confined.0), "{confined:?}");
        // An animation that goes on, a spinner or a blinking element at 10
        // pictures a second: it plays on, rather than turning on and off.
        let on = (Duration::from_secs(20), Duration::from_millis(1));
        let going = starts(
            (true, true),
            (16, 16),
            Duration::from_millis(100),
            on,
            false,
        );
        eprintln!("an animation that goes on: started, stopped {going:?}");
        assert!(going.0 <= 1 && going.1 == 0, "{going:?}");
    }
}
