// SPDX-License-Identifier: AGPL-3.0-only
//! How long Chrome holds this page's next WebTransport session before it
//! sends it, as the page reckons it from its sessions that did not open.
//!
//! Chrome counts each session of a page that fails, or that the page closes
//! after Chrome sent it, against that page for five minutes. It holds each
//! new session of the page before sending it: 10 ms doubled for each session
//! counted, up to a minute, times a random factor from 0.5 to 1.5. A page
//! that could not reach its computer for a minute holds its next session
//! for tens of seconds, so the computer seen again, or a tap, would not
//! link again at once. A new page starts with nothing counted: such a page
//! starts again as a new page instead ([`Throttle::fresh_page`]).
//!
//! The page counts every session that did not open, including those Chrome
//! never sent: it reckons Chrome's hold at its longest.

use std::collections::VecDeque;

/// How long Chrome counts a session that failed, in milliseconds.
pub const COUNTED_MS: f64 = 300_000.0;
/// The hold, in milliseconds, from which the page starts again as a new page
/// rather than wait for its next session: eight sessions counted. A session
/// closed before it opened leaves its place in Chrome's queue, so the next
/// may wait twice as long.
pub const FRESH_PAGE_AT_MS: f64 = 1_000.0;
/// Most sessions Chrome counts for a page: it refuses more.
const MOST_COUNTED: usize = 64;

/// The page's sessions that did not open, by when they closed.
#[derive(Debug, Default)]
pub struct Throttle {
    failed: VecDeque<f64>,
}

impl Throttle {
    /// `sessions` sessions of the page did not open, at `now` (milliseconds).
    pub fn failed(&mut self, now: f64, sessions: u32) {
        self.forget(now);
        for _ in 0..sessions {
            if self.failed.len() == MOST_COUNTED {
                self.failed.pop_front();
            }
            self.failed.push_back(now);
        }
    }

    /// The sessions Chrome still counts at `now`.
    pub fn counted(&mut self, now: f64) -> usize {
        self.forget(now);
        self.failed.len()
    }

    /// The longest Chrome holds a session the page starts at `now`, in
    /// milliseconds.
    pub fn held_ms(&mut self, now: f64) -> f64 {
        match self.counted(now) {
            0 => 0.0,
            n => {
                let doubled = 10.0 * 2f64.powi(n.min(14) as i32 - 1);
                doubled.min(60_000.0) * 1.5
            }
        }
    }

    /// True if a page linking again at `now`, as when it is seen again,
    /// should start again as a new page: Chrome would hold its next session
    /// [`FRESH_PAGE_AT_MS`] or longer.
    pub fn fresh_page(&mut self, now: f64) -> bool {
        self.held_ms(now) >= FRESH_PAGE_AT_MS
    }

    fn forget(&mut self, now: f64) {
        while self
            .failed
            .front()
            .is_some_and(|&at| now - at >= COUNTED_MS)
        {
            self.failed.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_failed_session_doubles_the_hold_up_to_a_minute_and_a_half() {
        let mut t = Throttle::default();
        assert_eq!(t.held_ms(0.0), 0.0);
        t.failed(0.0, 1);
        assert_eq!(t.held_ms(0.0), 15.0);
        t.failed(0.0, 2);
        assert_eq!(t.held_ms(0.0), 60.0);
        t.failed(0.0, 40);
        assert_eq!(t.held_ms(0.0), 90_000.0);
        t.failed(0.0, 100);
        assert_eq!(t.counted(0.0), MOST_COUNTED);
    }

    #[test]
    fn a_failed_session_is_counted_for_five_minutes() {
        let mut t = Throttle::default();
        t.failed(0.0, 2);
        t.failed(60_000.0, 1);
        assert_eq!(t.counted(COUNTED_MS - 1.0), 3);
        assert_eq!(t.counted(COUNTED_MS), 1);
        assert_eq!(t.counted(60_000.0 + COUNTED_MS), 0);
        assert_eq!(t.held_ms(60_000.0 + COUNTED_MS), 0.0);
    }

    #[test]
    fn eight_sessions_counted_make_a_new_page_link_sooner() {
        let mut t = Throttle::default();
        t.failed(0.0, 7);
        assert!(!t.fresh_page(1_000.0), "{}", t.held_ms(1_000.0));
        t.failed(1_000.0, 1);
        assert!(t.fresh_page(1_000.0), "{}", t.held_ms(1_000.0));
        // Five minutes later Chrome counts only the last.
        assert!(!t.fresh_page(COUNTED_MS + 500.0));
    }
}
