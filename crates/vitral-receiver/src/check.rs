// SPDX-License-Identifier: AGPL-3.0-only
//! When this receiver says what it shows (`Message::Check`, specification
//! section 5.17), for the sender to say in its log whether it shows exactly
//! what the computer does: once its picture has stood still, the sum the
//! same two looks apart, and again when it changed, or now and then.

use std::time::{Duration, Instant};

/// How often the picture is summed, and the longest between two checks of
/// the same picture.
const LOOK_EVERY: Duration = Duration::from_secs(2);
const AGAIN_AFTER: Duration = Duration::from_secs(30);

/// The looks at the picture of one session.
pub(crate) struct Checks {
    next: Instant,
    /// The sum at the last look.
    last: Option<u64>,
    /// The sum last checked, and when.
    checked: Option<(u64, Instant)>,
}

impl Checks {
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            next: now + LOOK_EVERY,
            last: None,
            checked: None,
        }
    }

    /// Whether the picture is to be summed at `now`.
    pub(crate) fn due(&self, now: Instant) -> bool {
        now >= self.next
    }

    /// The picture summed `sum` at `now`: true if it is to be checked.
    pub(crate) fn looked(&mut self, sum: u64, now: Instant) -> bool {
        self.next = now + LOOK_EVERY;
        let still = self.last.replace(sum) == Some(sum);
        let fresh = match self.checked {
            Some((was, at)) => was != sum || now - at >= AGAIN_AFTER,
            None => true,
        };
        if still && fresh {
            self.checked = Some((sum, now));
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_still_picture_is_checked_once_then_now_and_then() {
        let t = Instant::now();
        let mut c = Checks::new(t);
        assert!(!c.due(t));
        assert!(c.due(t + LOOK_EVERY));
        assert!(!c.looked(1, t + LOOK_EVERY), "not still yet");
        assert!(c.looked(1, t + 2 * LOOK_EVERY), "still: checked");
        assert!(!c.looked(1, t + 3 * LOOK_EVERY), "checked already");
        assert!(!c.looked(2, t + 4 * LOOK_EVERY), "it moved");
        assert!(c.looked(2, t + 5 * LOOK_EVERY), "still again");
        assert!(
            c.looked(2, t + 5 * LOOK_EVERY + AGAIN_AFTER),
            "again after a while"
        );
    }
}
