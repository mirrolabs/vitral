// SPDX-License-Identifier: AGPL-3.0-only
//! The decision log: for a large change that goes exactly while the
//! receiver could show it as video, the rule that kept it exact.
//!
//! A menu that opens goes as video or exactly through several rules, of the
//! motion ([`crate::motion::Motion::why_no_start`]), of the windows
//! ([`crate::windows_map::Verdict`]) and of the layer's tiles. The log says
//! which one decided, once for each change, as
//! `motion: a change of N tiles in window <id> (<class>) goes exactly: <reason>`.

use std::time::{Duration, Instant};

/// The share of the screen's tiles, as a divisor, that a change must touch
/// to be said: a fortieth, as a burst's ([`crate::motion::Motion::burst`]).
const SHARE: usize = 40;
/// How long without a large change ends one: a few pictures' time.
const ENDS_AFTER: Duration = Duration::from_millis(300);
/// The least time between two lines, for changes that come one after
/// another.
const EVERY: Duration = Duration::from_secs(1);

/// What the decision log said of late.
#[derive(Debug, Default)]
pub(super) struct WhyExact {
    /// When the change going on was last seen.
    last: Option<Instant>,
    /// The change going on was said.
    said_change: bool,
    said: Option<Instant>,
}

/// The window a change is in, as the log names it.
pub(super) struct Place<'a> {
    pub(super) window: Option<u64>,
    pub(super) class: Option<&'a str>,
}

impl WhyExact {
    /// Takes one look at `now` at a change of `tiles` of the screen's
    /// `total` tiles, `exact` if none of them shows the video, in `place`.
    /// Returns the line to say, built by `why` only then: for the first
    /// look of a large change that goes exactly, at most once every
    /// [`EVERY`].
    pub(super) fn look(
        &mut self,
        now: Instant,
        (tiles, total): (usize, usize),
        exact: bool,
        place: Place<'_>,
        why: impl FnOnce() -> String,
    ) -> Option<String> {
        if total == 0 || tiles.saturating_mul(SHARE) < total {
            return None;
        }
        if self
            .last
            .is_none_or(|at| now.saturating_duration_since(at) >= ENDS_AFTER)
        {
            self.said_change = false;
        }
        self.last = Some(now);
        let soon = self
            .said
            .is_some_and(|at| now.saturating_duration_since(at) < EVERY);
        if !exact || self.said_change || soon {
            return None;
        }
        (self.said_change, self.said) = (true, Some(now));
        let window = place
            .window
            .map_or_else(|| "none".to_string(), |id| format!("{id:x}"));
        Some(format!(
            "motion: a change of {tiles} tiles in window {window} ({}) goes exactly: {}",
            place.class.unwrap_or("-"),
            why()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place() -> Place<'static> {
        Place {
            window: Some(0x2a),
            class: Some("Windows.UI.Core.CoreWindow"),
        }
    }

    #[test]
    fn a_large_change_that_goes_exactly_is_said_once() {
        let start = Instant::now();
        let mut log = WhyExact::default();
        let why = || "window-aware: shell window Windows.UI.Core.CoreWindow".to_string();
        // A menu of 300 tiles of 4000 opens over 300 ms, every 16 ms.
        let mut said = Vec::new();
        for i in 0..18 {
            let at = start + Duration::from_millis(16 * i);
            said.extend(log.look(at, (300, 4000), true, place(), why));
        }
        assert_eq!(
            said,
            [
                "motion: a change of 300 tiles in window 2a (Windows.UI.Core.CoreWindow) \
              goes exactly: window-aware: shell window Windows.UI.Core.CoreWindow"
            ]
        );
        // A small change, or one that shows the video, is not said.
        let later = start + Duration::from_secs(5);
        assert!(log.look(later, (50, 4000), true, place(), why).is_none());
        let later = later + Duration::from_secs(1);
        assert!(log.look(later, (300, 4000), false, place(), why).is_none());
        // The next change is said, a second after the last line at least.
        let next = later + Duration::from_millis(500);
        assert!(log.look(next, (300, 4000), true, place(), why).is_some());
        let soon = next + Duration::from_millis(400);
        assert!(log.look(soon, (300, 4000), true, place(), why).is_none());
    }
}
