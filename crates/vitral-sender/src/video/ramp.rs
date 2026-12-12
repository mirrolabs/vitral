// SPDX-License-Identifier: AGPL-3.0-only
//! The bit rate of a steady layer's encoder ([`super::VideoSettings::steady`])
//! as it follows the tiles that show the video: up by steps, down late.
//!
//! The target follows the share of the layer's tiles that show the video
//! ([`super::scale::area_factor`]): a page that entered the video whole and
//! left it again, around a film in a window, moved a phone's bit rate from
//! 5 to 11 to 8 to 13 Mbit/s within seconds, each rise at once, onto a
//! Wi-Fi link that could not take the leaps. Here the encoder is
//! re-targeted only for a change of at least [`STEP`], rises by
//! [`RISE`] at most every [`RISE_EVERY`], and falls once a smaller target
//! has lasted [`FALL_AFTER`]. A crowded link still lowers it at once
//! ([`link_share`]).

use std::time::{Duration, Instant};

/// The least change, as a share of the bit rate, the encoder is
/// re-targeted for.
const STEP: f64 = 0.2;
/// How much the bit rate may grow in one step, and how often: from the
/// least share an area takes to all of it in about 1.5 s.
const RISE: f64 = 1.5;
const RISE_EVERY: Duration = Duration::from_millis(500);
/// How long a smaller target must last before the bit rate follows it
/// down: longer than a page that enters the video and goes back to exact.
const FALL_AFTER: Duration = Duration::from_secs(2);

/// When a steady layer's encoder was last re-targeted, and since when a
/// smaller target has lasted.
#[derive(Debug, Default)]
pub(super) struct Ramp {
    retargeted: Option<Instant>,
    smaller_since: Option<Instant>,
}

impl Ramp {
    /// The share of its bit rate to re-target an encoder now at `current`
    /// to, at `now`, for a target of `wanted`. Returns `None` to keep it:
    /// a small change, a rise sooner than [`RISE_EVERY`] after the last
    /// step, or a fall before [`FALL_AFTER`].
    pub(super) fn next(&mut self, current: f64, wanted: f64, now: Instant) -> Option<f64> {
        if wanted <= current * (1.0 - STEP) {
            let since = *self.smaller_since.get_or_insert(now);
            if now.saturating_duration_since(since) < FALL_AFTER {
                return None;
            }
            self.stepped(now);
            return Some(wanted);
        }
        self.smaller_since = None;
        let soon = self
            .retargeted
            .is_some_and(|at| now.saturating_duration_since(at) < RISE_EVERY);
        if wanted < current * (1.0 + STEP) || soon {
            return None;
        }
        self.stepped(now);
        Some(wanted.min(current * RISE))
    }

    /// The encoder was re-targeted at `now`, here or for the link.
    pub(super) fn stepped(&mut self, now: Instant) {
        self.retargeted = Some(now);
        self.smaller_since = None;
    }
}

/// The share of its bit rate an encoder now at `current` goes at once the
/// link allows `wanted` (its share for the link, times the area's): less at
/// once, as a crowded link must not wait; more only by the steps of
/// [`Ramp::next`], so `current` is kept.
pub(super) fn link_share(current: f64, wanted: f64) -> f64 {
    wanted.min(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_entering_and_leaving_the_video_moves_the_bit_rate_by_steps() {
        let start = Instant::now();
        let mut ramp = Ramp::default();
        let mut current = 0.3;
        let mut retargets = 0;
        // Every 100 ms for 10 s: the whole page in the video for 700 ms,
        // then only a film in a window, as a phone's 2516 tiles went from
        // 2445 to 149 and back.
        for tick in 0..100u32 {
            let at = Duration::from_millis(100) * tick;
            let wanted = if at.as_millis() % 1400 < 700 {
                1.0
            } else {
                0.3
            };
            if let Some(next) = ramp.next(current, wanted, start + at) {
                assert!(next <= current * RISE + 1e-9, "{current} to {next}");
                current = next;
                retargets += 1;
            }
        }
        // It rose by steps, and never fell back for so short a dip.
        assert!(retargets <= 4, "{retargets} re-targets");
        assert!((current - 1.0).abs() < 1e-9, "{current}");
    }

    #[test]
    fn a_smaller_target_that_lasts_lowers_the_bit_rate() {
        let start = Instant::now();
        let mut ramp = Ramp::default();
        assert_eq!(ramp.next(1.0, 0.3, start), None);
        assert_eq!(ramp.next(1.0, 0.3, start + FALL_AFTER / 2), None);
        assert_eq!(ramp.next(1.0, 0.3, start + FALL_AFTER), Some(0.3));
        // Small changes keep the encoder's.
        assert_eq!(ramp.next(0.3, 0.33, start + FALL_AFTER * 3), None);
        assert_eq!(ramp.next(0.3, 0.27, start + FALL_AFTER * 9), None);
    }

    #[test]
    fn a_rise_goes_by_steps_apart() {
        let start = Instant::now();
        let mut ramp = Ramp::default();
        assert_eq!(ramp.next(0.3, 1.0, start), Some(0.3 * RISE));
        assert_eq!(ramp.next(0.45, 1.0, start + RISE_EVERY / 2), None);
        let next = ramp.next(0.45, 1.0, start + RISE_EVERY).unwrap();
        assert!((next - 0.675).abs() < 1e-9);
        assert_eq!(ramp.next(0.675, 1.0, start + RISE_EVERY * 2), Some(1.0));
    }

    #[test]
    fn a_crowded_link_lowers_at_once_and_a_free_one_waits_for_the_steps() {
        assert_eq!(link_share(1.0, 0.25), 0.25);
        assert_eq!(link_share(0.25, 1.0), 0.25);
    }
}
