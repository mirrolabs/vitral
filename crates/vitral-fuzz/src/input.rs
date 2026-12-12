// SPDX-License-Identifier: AGPL-3.0-only
//! The input harness: a hostile receiver's input against a sender.

use std::collections::VecDeque;

use vitral_engine::pen::{thin, Pen, Step};
use vitral_engine::{Engine, EngineConfig};
use vitral_proto::{caps, pen, Message, Role, VERSION};

use crate::Bytes;

/// Plays a hostile receiver's input against a sender. Layout: four bytes
/// with the capabilities the receiver offers, four more with its second word
/// where the first offers `caps::MORE`, then frames of `[u8 length]
/// [payload]`. Each message is checked as a sender checks it (an engine that
/// takes every kind of input, with outputs 0 and 1); those accepted queue
/// up, and every eighth frame, or at the end, the queue is thinned as a
/// sender's input thread does ([`thin`]) and its pens put in order
/// ([`Pen`]). Then the link ends, and what the engine releases is played
/// too. Panics if a touch, a lift or a departure of the pen was dropped,
/// if the pen's steps do not follow each other as a tablet's do, or if a
/// value is out of its range. Returns how many messages were accepted.
pub fn input(data: &[u8]) -> usize {
    let mut input = Bytes(data);
    let mut engine = Engine::new(EngineConfig {
        accept_input: true,
        accept_touch: true,
        accept_text: true,
        accept_pen: true,
        accept_finger_scroll: true,
        ..EngineConfig::default()
    });
    let offered = input.u32();
    engine
        .accept_hello(&Message::Hello {
            version: VERSION,
            role: Role::Receiver,
            caps: offered,
        })
        .expect("a valid hello is accepted");
    // The receiver's second word, where both announced one: a pen or not.
    if offered & caps::MORE != 0 {
        let _ = engine.accept_features(input.u32());
    }
    for output in 0..2 {
        engine.add_output(output, 64, 64, 60_000).unwrap();
    }
    let mut player = Player::default();
    let mut queued = VecDeque::new();
    let mut accepted = 0;
    let mut frames = 0;
    while !input.is_empty() {
        let len = usize::from(input.byte());
        let Ok(msg) = vitral_proto::decode(input.take(len)) else {
            continue;
        };
        if engine.check_input(&msg).is_err() {
            // A sender closes the link; the harness goes on, as a new one.
            continue;
        }
        if matches!(msg, Message::Pen { .. }) {
            assert_ne!(engine.negotiated_more() & caps::more::PEN, 0);
        }
        if matches!(msg, Message::FingerScroll { .. }) {
            assert_ne!(engine.negotiated_more() & caps::more::FINGER_SCROLL, 0);
        }
        accepted += 1;
        queued.push_back(msg);
        frames += 1;
        if frames % 8 == 0 {
            player.drain(&mut queued);
        }
    }
    player.drain(&mut queued);
    queued.extend(engine.release_held());
    player.drain(&mut queued);
    assert_eq!(player.at, Step::Out, "the pen stays after the link ended");
    accepted
}

/// Plays pens as a sender does, and checks what it plays.
struct Player {
    pen: Pen,
    /// The last step played; [`Step::Out`] while away.
    at: Step,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            pen: Pen::default(),
            at: Step::Out,
        }
    }
}

impl Player {
    fn drain(&mut self, queued: &mut VecDeque<Message>) {
        let before = queued.iter().filter(|m| lasting(m)).count();
        let mut kept = 0;
        while let Some(first) = queued.pop_front() {
            let thinned = thin(first, queued);
            kept += thinned.iter().filter(|m| lasting(m)).count();
            for msg in &thinned {
                self.play(msg);
            }
        }
        assert_eq!(
            kept, before,
            "a touch, a lift or a departure was thinned out"
        );
    }

    fn play(&mut self, msg: &Message) {
        for (step, at) in self.pen.apply(msg) {
            let follows = match self.at {
                Step::Out => step == Step::Hover,
                Step::Hover | Step::Up => matches!(step, Step::Hover | Step::Down | Step::Out),
                Step::Down | Step::Move => matches!(step, Step::Move | Step::Up),
            };
            assert!(follows, "{step:?} after {:?}", self.at);
            let touches = matches!(step, Step::Down | Step::Move);
            assert!(touches || at.pressure == 0, "{step:?} presses");
            assert!(at.tilt_x.unsigned_abs() <= 90 && at.tilt_y.unsigned_abs() <= 90);
            assert!(at.twist <= pen::MAX_TWIST);
            self.at = step;
        }
        let touching = matches!(self.at, Step::Down | Step::Move);
        assert_eq!(self.pen.touches(), touching);
    }
}

/// True for a pen's samples that must never be thinned out: a touch, a lift
/// and a departure.
fn lasting(msg: &Message) -> bool {
    matches!(msg, Message::Pen { phase, .. } if !matches!(*phase, pen::HOVER | pen::MOVE))
}
