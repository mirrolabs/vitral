// SPDX-License-Identifier: AGPL-3.0-only
//! Why what moves did not start video: the rule of [`Motion`] that kept a
//! change exact, named for the log (`crate::screen::serve`'s decision log).

use std::time::Instant;

use super::pressed::BURST_FOR;
use super::steady::{DWELL, LARGE_SHARE, STARTS_SHARE};
use super::Motion;

impl Motion {
    /// The rule that keeps the latest picture from starting video at `now`,
    /// in a few words for the log: the first that applies of
    ///
    /// 1. a steady screen rests within `DWELL` of its video's stop;
    /// 2. the picture came too long ago to be a burst;
    /// 3. it changed too few tiles: a steady screen's start share, or a
    ///    burst's;
    /// 4. a window moves, or content scrolled, which holds the burst back;
    /// 5. sustained motion was seen but is not confirmed yet.
    pub fn why_no_start(&self, now: Instant) -> String {
        let total = (self.columns * self.rows) as usize;
        if self.rests(now) {
            return format!(
                "rests within DWELL: video stopped less than {} s ago, and only a change \
                 of 1/{LARGE_SHARE} of the tiles starts it again",
                DWELL.as_secs()
            );
        }
        let Some(last) = self.pictures.back() else {
            return "no picture changed lately".into();
        };
        let ago = now.saturating_duration_since(last.at);
        if ago > BURST_FOR {
            return format!(
                "burst passed: its picture came {} ms ago, over {} ms",
                ago.as_millis(),
                BURST_FOR.as_millis()
            );
        }
        let least = self.burst_least(now);
        if last.tiles < least {
            let expected = if self.expected(now) {
                ", after a click"
            } else {
                ""
            };
            return if self.strict() {
                format!(
                    "steady start share: {} of {total} tiles, 1/{STARTS_SHARE} needed",
                    last.tiles
                )
            } else {
                format!(
                    "too small for a burst: {} of {total} tiles, {least} needed{expected}",
                    last.tiles
                )
            };
        }
        if self.no_video(now) {
            return if self.windows_moving(now) {
                "burst held back: a window moves".into()
            } else {
                "burst held back: content scrolled".into()
            };
        }
        if self.seen_since.is_some() {
            return "sustained motion not confirmed yet".into();
        }
        "no burst and no sustained motion".into()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::tests::changed;
    use super::*;

    #[test]
    fn each_rule_that_keeps_a_change_exact_is_named() {
        let start = Instant::now();
        // A steady screen: a menu of 300 by 300 pixels is under an eighth.
        let mut m = Motion::new(1920, 1080).steady(true);
        m.picture(start, &changed(1080, (100, 200, 300, 300)));
        let why = m.why_no_start(start);
        assert!(why.starts_with("steady start share"), "{why}");
        // Confined to its window, it is a burst; content scrolled holds it.
        let mut m = Motion::new(1920, 1080).steady(true).confined(true);
        m.scrolled(start);
        m.picture(start, &changed(1080, (100, 200, 300, 300)));
        assert!(!m.burst(start));
        assert_eq!(m.why_no_start(start), "burst held back: content scrolled");
        // Long after: the burst passed.
        let later = start + Duration::from_millis(400);
        assert!(m.why_no_start(later).starts_with("burst passed"));
    }
}
