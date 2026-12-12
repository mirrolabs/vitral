// SPDX-License-Identifier: AGPL-3.0-only
//! When a changed list of windows goes to the devices: once it held for one
//! look, so that a title that changes many times a second (a terminal, a
//! page loading) or a window dragged does not send a list at each look; and
//! at the latest [`HOLD_AT_MOST`] after it first changed, so that a title
//! that never rests still shows.

use std::time::{Duration, Instant};

/// The longest a changed list waits.
pub const HOLD_AT_MOST: Duration = Duration::from_secs(2);

/// A list seen, not yet sent, and since when the list differs.
#[derive(Debug)]
pub struct Settle<T> {
    held: Option<(T, Instant)>,
}

impl<T> Default for Settle<T> {
    fn default() -> Self {
        Self { held: None }
    }
}

impl<T: PartialEq> Settle<T> {
    /// The list to send after a look at `now` saw `seen`, while `sent` is the
    /// one the devices have: `seen` once the look before saw it too, or once
    /// the list has differed for [`HOLD_AT_MOST`]; nothing otherwise.
    pub fn look(&mut self, now: Instant, seen: T, sent: &T) -> Option<T> {
        if seen == *sent {
            self.held = None;
            return None;
        }
        match self.held.take() {
            Some((before, since)) if before == seen || now >= since + HOLD_AT_MOST => Some(seen),
            Some((_, since)) => {
                self.held = Some((seen, since));
                None
            }
            None => {
                self.held = Some((seen, now));
                None
            }
        }
    }

    /// Forgets what was held: the list goes now, as after a window moved.
    pub fn clear(&mut self) {
        self.held = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_goes_once_it_held_for_one_look() {
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        let mut s = Settle::default();
        assert_eq!(s.look(ms(0), 1, &1), None, "unchanged");
        assert_eq!(s.look(ms(300), 2, &1), None, "changed: held");
        assert_eq!(s.look(ms(600), 2, &1), Some(2), "held for a look");
        assert_eq!(s.look(ms(900), 2, &2), None, "sent");
        // Back to what was sent before it went: nothing to send.
        assert_eq!(s.look(ms(1200), 3, &2), None);
        assert_eq!(s.look(ms(1500), 2, &2), None);
        assert_eq!(s.look(ms(1800), 3, &2), None, "held afresh");
    }

    #[test]
    fn a_list_that_never_rests_goes_after_the_longest_hold() {
        let t = Instant::now();
        let mut s = Settle::default();
        let mut sent = Vec::new();
        for (n, seen) in (1..=12u64).enumerate() {
            let now = t + Duration::from_millis(300 * n as u64);
            if let Some(list) = s.look(now, seen, &0) {
                sent.push((n, list));
            }
        }
        // Changed at every look from 0 ms: sent at 2.1 s, then waits again.
        assert_eq!(sent, [(7, 8)]);
        s.clear();
        assert_eq!(s.look(t, 5, &0), None, "cleared: held afresh");
    }
}
