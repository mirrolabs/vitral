// SPDX-License-Identifier: AGPL-3.0-only
//! How long the computer takes to answer: from a touch, a click, a key or a
//! wheel turned on the device to the next picture that changes, as the page
//! draws it. That is the whole way round: the input to the computer, its
//! program answering, the picture recorded, coded and sent, then decoded and
//! drawn here; the screen shows it at its next refresh, a few milliseconds
//! later. Only input given while the picture was still counts, so that a
//! video playing is not taken for the answer; and an input nothing answers
//! within [`GIVE_UP_MS`] does not count. Every [`SAMPLES`] answers, the
//! median, fastest and slowest go to the sender's log.

use vitral_proto::{pen, touch, Message};

/// How long the picture must have been still before an input, in ms.
const STILL_MS: f64 = 250.0;
/// An input nothing answers within this, in ms, is not counted.
const GIVE_UP_MS: f64 = 1500.0;
/// Answers said together in the log.
const SAMPLES: usize = 10;

/// The input waiting for its answer, and the answers not said yet.
#[derive(Debug, Default)]
pub(crate) struct Response {
    asked_at: Option<f64>,
    changed_at: f64,
    answers: Vec<f64>,
}

impl Response {
    /// An input that asks for an answer, given at `now`.
    pub(crate) fn asked(&mut self, now: f64) {
        if self.asked_at.is_some_and(|at| now - at < GIVE_UP_MS) {
            return;
        }
        self.asked_at = (now - self.changed_at >= STILL_MS).then_some(now);
    }

    /// The picture changed at `now`; the answers to say, once there are
    /// [`SAMPLES`] of them.
    pub(crate) fn changed(&mut self, now: f64) -> Option<Vec<f64>> {
        self.changed_at = now;
        let asked = self.asked_at.take()?;
        if now - asked > GIVE_UP_MS {
            return None;
        }
        self.answers.push(now - asked);
        (self.answers.len() >= SAMPLES).then(|| std::mem::take(&mut self.answers))
    }
}

/// True for input that asks the computer for an answer: a press, a finger
/// that touches, a wheel turned. Moves and releases do not.
pub(crate) fn asks(msg: &Message) -> bool {
    matches!(
        msg,
        Message::PointerButton { pressed: true, .. }
            | Message::Key { pressed: true, .. }
            | Message::PointerAxis { .. }
            | Message::Text { .. }
    ) || matches!(msg, Message::Touch { phase, .. } if *phase == touch::DOWN)
        || matches!(msg, Message::Pen { phase, .. } if *phase == pen::DOWN)
}

/// The line for the log of `answers`, in ms.
pub(crate) fn line(mut answers: Vec<f64>) -> String {
    answers.sort_by(f64::total_cmp);
    let at = |i: usize| answers.get(i).copied().unwrap_or(0.0);
    format!(
        "vitral: answers: from a touch, click or key to the picture that changed, {} times: \
         median {:.0} ms, fastest {:.0} ms, slowest {:.0} ms",
        answers.len(),
        at(answers.len() / 2),
        at(0),
        at(answers.len().saturating_sub(1)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_input_on_a_still_picture_is_answered_by_the_next_change() {
        let mut r = Response::default();
        for i in 0..SAMPLES - 1 {
            r.asked(1000.0 * (i + 1) as f64);
            assert!(r.changed(1000.0 * (i + 1) as f64 + 40.0).is_none());
        }
        r.asked(1000.0 * SAMPLES as f64);
        let said = r.changed(1000.0 * SAMPLES as f64 + 40.0).unwrap();
        assert_eq!(said.len(), SAMPLES);
        assert_eq!(said[0], 40.0);
        assert!(line(said).contains("median 40 ms"));
    }

    #[test]
    fn a_picture_already_changing_or_no_answer_is_not_counted() {
        let mut r = Response::default();
        // A video plays: the picture changed 10 ms before the touch.
        r.changed(990.0);
        r.asked(1000.0);
        assert!(r.changed(1016.0).is_none());
        assert!(r.answers.is_empty());
        // Nothing answers for two seconds: not counted.
        r.asked(5000.0);
        assert!(r.changed(7000.0).is_none());
        assert!(r.answers.is_empty());
    }

    #[test]
    fn presses_touches_and_wheels_ask_moves_and_releases_do_not() {
        assert!(asks(&Message::PointerButton {
            button: 0x110,
            pressed: true
        }));
        assert!(!asks(&Message::PointerButton {
            button: 0x110,
            pressed: false
        }));
        assert!(!asks(&Message::PointerMotion {
            output: 0,
            x: 1,
            y: 1
        }));
        let finger = |phase| Message::Touch {
            output: 0,
            id: 1,
            phase,
            x: 0,
            y: 0,
            size: 0,
        };
        assert!(asks(&finger(touch::DOWN)));
        assert!(!asks(&finger(touch::MOVE)));
        let stylus = |phase| Message::Pen {
            output: 0,
            phase,
            x: 0,
            y: 0,
            pressure: 100,
            tilt_x: 0,
            tilt_y: 0,
            twist: 0,
            buttons: 0,
        };
        assert!(asks(&stylus(pen::DOWN)));
        assert!(!asks(&stylus(pen::MOVE)));
    }
}
