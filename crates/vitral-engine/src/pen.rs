// SPDX-License-Identifier: AGPL-3.0-only
//! A receiver's pen, prepared for a sender to inject into its own system
//! (on Windows, a synthetic pen device in `vitral-windows`).
//!
//! [`Pen`] turns the receiver's `Pen` messages into steps in the order a
//! tablet driver reports them. [`thin`] drops queued samples a sender has
//! no time to apply, so it never falls behind a pen that samples faster than
//! it can inject, without ever losing a touch or a lift.

use std::collections::VecDeque;

use vitral_proto::{pen, Message};

/// The number of most recent queued moves applied from a run of moves while
/// touching. All the points of a stroke since the last picture are applied
/// when the sender keeps up; no more than this when it falls behind.
pub const KEEP_TOUCHING: usize = 8;

/// One step of the pen, in the order a tablet driver reports them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The pen hovers near the screen without touching it.
    Hover,
    /// The tip touched the screen.
    Down,
    /// The pen moved, or its pressure changed, while touching.
    Move,
    /// The tip lifted; the pen still hovers.
    Up,
    /// The pen left the detection range.
    Out,
}

/// The pen's state at a step: position, in the output's pixels, and values.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sample {
    /// Horizontal position on the output, in pixels.
    pub x: i32,
    /// Vertical position on the output, in pixels.
    pub y: i32,
    /// 0 to [`pen::MAX_PRESSURE`]; always 0 unless the step touches.
    pub pressure: u16,
    /// Tilt along the X axis, within ±[`pen::MAX_TILT`] degrees.
    pub tilt_x: i8,
    /// Tilt along the Y axis, within ±[`pen::MAX_TILT`] degrees.
    pub tilt_y: i8,
    /// Rotation about the pen's axis, up to [`pen::MAX_TWIST`] degrees.
    pub twist: u16,
    /// The barrel button is held.
    pub barrel: bool,
    /// The eraser end is in use.
    pub eraser: bool,
}

/// Where the pen is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum State {
    #[default]
    Away,
    Hovering,
    Touching,
}

/// The state of a receiver's pen as the sender injects it.
#[derive(Debug, Default)]
pub struct Pen {
    state: State,
    last: Sample,
}

impl Pen {
    /// The steps that inject `msg`, a `Pen` message from the receiver, in
    /// order.
    ///
    /// Returns no step for any other message, for a pen that moves or lifts
    /// without touching, or for one that leaves range without having been
    /// near. Missing steps are inserted: a pen that touches while away
    /// hovers first, and one that hovers or leaves while touching lifts
    /// first. Every value is clamped to its range, and the pressure is 0
    /// unless the step touches.
    pub fn apply(&mut self, msg: &Message) -> Vec<(Step, Sample)> {
        let Message::Pen {
            phase,
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            twist,
            buttons,
            ..
        } = *msg
        else {
            return Vec::new();
        };
        let tilt = |t: i8| t.clamp(-pen::MAX_TILT, pen::MAX_TILT);
        let mut at = Sample {
            x,
            y,
            pressure,
            tilt_x: tilt(tilt_x),
            tilt_y: tilt(tilt_y),
            twist: twist.min(pen::MAX_TWIST),
            barrel: buttons & pen::BARREL != 0,
            eraser: buttons & pen::ERASER != 0,
        };
        if phase == pen::OUT {
            // A pen leaving range is reported at its last position.
            (at.x, at.y) = (self.last.x, self.last.y);
        }
        let steps: &[Step] = match (self.state, phase) {
            (State::Away, pen::HOVER) | (State::Hovering, pen::HOVER) => &[Step::Hover],
            (State::Touching, pen::HOVER) => &[Step::Up, Step::Hover],
            (State::Away, pen::DOWN) => &[Step::Hover, Step::Down],
            (State::Hovering, pen::DOWN) => &[Step::Down],
            (State::Touching, pen::DOWN | pen::MOVE) => &[Step::Move],
            (State::Touching, pen::UP) => &[Step::Up],
            (State::Touching, pen::OUT) => &[Step::Up, Step::Out],
            (State::Hovering, pen::OUT) => &[Step::Out],
            _ => &[],
        };
        let out = steps
            .iter()
            .map(|&step| {
                let touches = matches!(step, Step::Down | Step::Move);
                let pressure = if touches { at.pressure } else { 0 };
                (step, Sample { pressure, ..at })
            })
            .collect();
        if let Some(&last) = steps.last() {
            self.state = match last {
                Step::Hover | Step::Up => State::Hovering,
                Step::Down | Step::Move => State::Touching,
                Step::Out => State::Away,
            };
            self.last = at;
        }
        out
    }

    /// The steps that take the pen out of range from wherever it is, for
    /// when the receiver disconnects or the system rejected a step.
    pub fn away(&mut self) -> Vec<(Step, Sample)> {
        self.apply(&Message::Pen {
            output: 0,
            phase: pen::OUT,
            x: 0,
            y: 0,
            pressure: 0,
            tilt_x: 0,
            tilt_y: 0,
            twist: 0,
            buttons: 0,
        })
    }

    /// Returns true while the pen touches the screen.
    pub fn touches(&self) -> bool {
        self.state == State::Touching
    }

    /// The last step and sample, for repeating while the pen is held still,
    /// as a tablet does; `None` while the pen is out of range.
    pub fn last(&self) -> Option<(Step, Sample)> {
        match self.state {
            State::Away => None,
            State::Hovering => Some((
                Step::Hover,
                Sample {
                    pressure: 0,
                    ..self.last
                },
            )),
            State::Touching => Some((Step::Move, self.last)),
        }
    }
}

/// Returns true if `later` may replace `earlier` while both wait to be
/// applied: both are `Pen` samples hovering, or both moving while touching,
/// on the same output with the same buttons.
pub fn replaces(earlier: &Message, later: &Message) -> bool {
    match (earlier, later) {
        (
            Message::Pen {
                output: o1,
                phase: p1,
                buttons: b1,
                ..
            },
            Message::Pen {
                output: o2,
                phase: p2,
                buttons: b2,
                ..
            },
        ) => o1 == o2 && p1 == p2 && b1 == b2 && matches!(*p1, pen::HOVER | pen::MOVE),
        _ => false,
    }
}

/// Thins a run of pen samples and returns those to apply now, in order.
///
/// The run is `first` and the samples at the front of `queued` that
/// [replace](replaces) it; they are removed from `queued`. Of a hovering
/// pen, only the latest sample is kept; of a pen moving while touching, the
/// latest [`KEEP_TOUCHING`]. Any other message, such as a touch or a lift,
/// is returned unchanged and never dropped.
pub fn thin(first: Message, queued: &mut VecDeque<Message>) -> Vec<Message> {
    let mut run = vec![first];
    while queued.front().is_some_and(|next| replaces(&run[0], next)) {
        run.extend(queued.pop_front());
    }
    let keep = match run[0] {
        Message::Pen { phase, .. } if phase == pen::MOVE => KEEP_TOUCHING,
        _ => 1,
    };
    let from = run.len().saturating_sub(keep);
    run.split_off(from)
}

#[cfg(test)]
mod tests;
