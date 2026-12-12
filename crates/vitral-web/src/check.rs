// SPDX-License-Identifier: AGPL-3.0-only
//! When the page says what it shows ([`vitral_proto::Message::Check`]):
//! once its picture has been still for a moment, now and then, so that the
//! sender says in its log whether this device shows exactly what the
//! computer does. The sender compares only a screen it sent whole and
//! exactly: a still one.

/// How long the picture must have been still, in milliseconds.
const STILL_MS: f64 = 1500.0;
/// The first check after the link opened, and the time between checks.
const FIRST_MS: f64 = 2000.0;
const EVERY_MS: f64 = 10_000.0;

/// When the picture last changed, and when the next check is due.
#[derive(Default)]
pub(crate) struct Checks {
    /// The sender takes checks on this link.
    taken: bool,
    changed: f64,
    next: f64,
}

impl Checks {
    /// A link opened at `now`; `taken` if the sender takes checks.
    pub(crate) fn start(&mut self, taken: bool, now: f64) {
        self.taken = taken;
        self.changed = now;
        self.next = now + FIRST_MS;
    }

    /// The picture changed at `now`.
    pub(crate) fn changed(&mut self, now: f64) {
        self.changed = now;
    }

    /// Whether a check is due at `now`; the next one is then due later.
    pub(crate) fn due(&mut self, now: f64) -> bool {
        if !self.taken || now < self.next || now - self.changed < STILL_MS {
            return false;
        }
        self.next = now + EVERY_MS;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_waits_for_a_still_picture_and_comes_now_and_then() {
        let mut c = Checks::default();
        assert!(!c.due(5000.0), "not before the link opened");
        c.start(true, 1000.0);
        assert!(!c.due(2500.0), "not before the first is due");
        c.changed(2500.0);
        assert!(!c.due(3500.0), "not while the picture moves");
        assert!(c.due(4000.0));
        assert!(!c.due(4100.0), "not again at once");
        assert!(c.due(14_000.0));
    }

    #[test]
    fn no_check_goes_to_a_sender_that_does_not_take_them() {
        let mut c = Checks::default();
        c.start(false, 0.0);
        assert!(!c.due(60_000.0));
    }
}
