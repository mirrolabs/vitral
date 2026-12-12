// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use vitral_proto::{caps, finger_scroll, pen, touch, Message, Role, VERSION};

use super::MAX_TOUCHING;
use crate::{Engine, EngineConfig, EngineError};

fn connected(accept_touch: bool, receiver_caps: u32) -> Engine {
    let config = EngineConfig {
        accept_input: true,
        accept_touch,
        ..EngineConfig::default()
    };
    let mut e = crate::testing::connected(config, receiver_caps);
    e.add_output(0, 100, 100, 60_000).unwrap();
    e
}

fn finger(id: u32, phase: u8) -> Message {
    Message::Touch {
        output: 0,
        id,
        phase,
        x: 5,
        y: 5,
        size: 0,
    }
}

#[test]
fn touch_is_offered_only_with_input() {
    let hello = |config: EngineConfig| match Engine::new(config).hello() {
        Message::Hello { caps, .. } => caps,
        _ => unreachable!(),
    };
    let touch_only = EngineConfig {
        accept_touch: true,
        ..EngineConfig::default()
    };
    assert_eq!(hello(touch_only) & caps::TOUCH, 0);
    let both = EngineConfig {
        accept_input: true,
        accept_touch: true,
        ..EngineConfig::default()
    };
    assert_ne!(hello(both) & caps::TOUCH, 0);
}

#[test]
fn text_needs_text_negotiated() {
    let text = Message::Text { text: "ñ".into() };
    let mut e = connected(false, caps::ALL);
    assert_eq!(
        e.check_input(&text),
        Err(EngineError::UnexpectedMessage("text"))
    );
    let mut e = Engine::new(EngineConfig {
        accept_input: true,
        accept_text: true,
        ..EngineConfig::default()
    });
    e.accept_hello(&Message::Hello {
        version: VERSION,
        role: Role::Receiver,
        caps: caps::ALL,
    })
    .unwrap();
    assert_eq!(e.check_input(&text), Ok(()));
}

fn stylus(output: u16, phase: u8) -> Message {
    Message::Pen {
        output,
        phase,
        x: 5,
        y: 5,
        pressure: 1000,
        tilt_x: 0,
        tilt_y: 0,
        twist: 0,
        buttons: 0,
    }
}

#[test]
fn a_pen_needs_pen_negotiated_and_a_known_output() {
    let mut e = connected(false, caps::ALL);
    assert_eq!(
        e.check_input(&stylus(0, pen::DOWN)),
        Err(EngineError::UnexpectedMessage("pen"))
    );
    // The receiver's second word of features: with a pen or without.
    let with_pen = |receiver_more| {
        let mut e = Engine::new(EngineConfig {
            accept_input: true,
            accept_pen: true,
            ..EngineConfig::default()
        });
        e.accept_hello(&Message::Hello {
            version: VERSION,
            role: Role::Receiver,
            caps: caps::ALL,
        })
        .unwrap();
        let negotiated = e.accept_features(receiver_more).unwrap();
        e.add_output(0, 100, 100, 60_000).unwrap();
        (e, negotiated)
    };
    let (mut e, negotiated) = with_pen(caps::more::ALL & !caps::more::PEN);
    assert_eq!(negotiated & caps::more::PEN, 0);
    assert!(e.check_input(&stylus(0, pen::HOVER)).is_err());
    let (mut e, negotiated) = with_pen(caps::more::ALL);
    assert_ne!(negotiated & caps::more::PEN, 0);
    assert_eq!(e.check_input(&stylus(0, pen::HOVER)), Ok(()));
    assert_eq!(
        e.check_input(&stylus(3, pen::DOWN)),
        Err(EngineError::UnknownOutput(3))
    );
    // A pen is offered only with input.
    let mut pen_only = Engine::new(EngineConfig {
        accept_pen: true,
        ..EngineConfig::default()
    });
    pen_only
        .accept_hello(&Message::Hello {
            version: VERSION,
            role: Role::Receiver,
            caps: caps::ALL,
        })
        .unwrap();
    assert_eq!(
        pen_only.accept_features(caps::more::ALL),
        Ok(caps::more::DELTA)
    );
}

#[test]
fn a_pen_in_range_goes_away_with_the_link() {
    let mut e = Engine::new(EngineConfig {
        accept_input: true,
        accept_pen: true,
        ..EngineConfig::default()
    });
    e.accept_hello(&Message::Hello {
        version: VERSION,
        role: Role::Receiver,
        caps: caps::ALL,
    })
    .unwrap();
    e.accept_features(caps::more::PEN).unwrap();
    e.add_output(0, 100, 100, 60_000).unwrap();
    e.add_output(1, 100, 100, 60_000).unwrap();
    e.check_input(&stylus(0, pen::HOVER)).unwrap();
    e.check_input(&stylus(0, pen::OUT)).unwrap();
    assert_eq!(e.release_held(), []);
    e.check_input(&stylus(1, pen::DOWN)).unwrap();
    e.check_input(&stylus(1, pen::MOVE)).unwrap();
    let ended = e.release_held();
    assert!(matches!(
        ended.as_slice(),
        [Message::Pen {
            output: 1,
            phase: pen::OUT,
            ..
        }]
    ));
    assert_eq!(e.release_held(), []);
}

fn scroll(output: u16, phase: u8) -> Message {
    Message::FingerScroll {
        output,
        phase,
        horizontal: 3 * finger_scroll::UNIT,
        vertical: 0,
    }
}

#[test]
fn finger_scrolling_needs_it_negotiated_and_ends_with_the_link() {
    let mut e = connected(false, caps::ALL);
    assert_eq!(
        e.check_input(&scroll(0, finger_scroll::MOVE)),
        Err(EngineError::UnexpectedMessage("finger-scroll"))
    );
    let with = |accept_finger_scroll, receiver_more| {
        let mut e = Engine::new(EngineConfig {
            accept_input: true,
            // A pen keeps a second word of features to negotiate.
            accept_pen: true,
            accept_finger_scroll,
            ..EngineConfig::default()
        });
        e.accept_hello(&Message::Hello {
            version: VERSION,
            role: Role::Receiver,
            caps: caps::ALL,
        })
        .unwrap();
        e.accept_features(receiver_more).unwrap();
        e.add_output(0, 100, 100, 60_000).unwrap();
        e
    };
    // An earlier receiver, or a sender that takes no finger scrolling.
    let mut e = with(true, caps::more::ALL & !caps::more::FINGER_SCROLL);
    assert!(e.check_input(&scroll(0, finger_scroll::MOVE)).is_err());
    let mut e = with(false, caps::more::ALL);
    assert!(e.check_input(&scroll(0, finger_scroll::MOVE)).is_err());
    let mut e = with(true, caps::more::ALL);
    assert_eq!(
        e.check_input(&scroll(2, finger_scroll::MOVE)),
        Err(EngineError::UnknownOutput(2))
    );
    // Ended by the finger: nothing left to end.
    e.check_input(&scroll(0, finger_scroll::MOVE)).unwrap();
    e.check_input(&scroll(0, finger_scroll::END)).unwrap();
    assert_eq!(e.release_held(), []);
    // Still scrolling when the link ends: it ends then.
    e.check_input(&scroll(0, finger_scroll::MOVE)).unwrap();
    assert_eq!(
        e.release_held(),
        [Message::FingerScroll {
            output: 0,
            phase: finger_scroll::END,
            horizontal: 0,
            vertical: 0,
        }]
    );
    // Offered only with input.
    let alone = Engine::new(EngineConfig {
        accept_finger_scroll: true,
        ..EngineConfig::default()
    });
    assert_eq!(alone.features(), None);
}

#[test]
fn fingers_need_touch_negotiated() {
    let mut e = connected(false, caps::ALL);
    assert_eq!(
        e.check_input(&finger(1, touch::DOWN)),
        Err(EngineError::UnexpectedMessage("touch"))
    );
    let mut e = connected(true, caps::ALL & !caps::TOUCH);
    assert!(e.check_input(&finger(1, touch::DOWN)).is_err());
}

#[test]
fn fingers_are_counted_and_ended_with_the_link() {
    let mut e = connected(true, caps::ALL);
    e.check_input(&finger(1, touch::DOWN)).unwrap();
    e.check_input(&finger(1, touch::MOVE)).unwrap();
    e.check_input(&finger(2, touch::DOWN)).unwrap();
    e.check_input(&finger(2, touch::UP)).unwrap();
    // A finger never seen may move: it is passed on, and ignored.
    e.check_input(&finger(9, touch::MOVE)).unwrap();
    let ended = e.release_held();
    assert_eq!(
        ended,
        [Message::Touch {
            output: 0,
            id: 1,
            phase: touch::CANCEL,
            x: 0,
            y: 0,
            size: 0,
        }]
    );
    assert_eq!(e.release_held(), []);

    for id in 0..MAX_TOUCHING as u32 {
        e.check_input(&finger(id, touch::DOWN)).unwrap();
    }
    assert_eq!(
        e.check_input(&finger(99, touch::DOWN)),
        Err(EngineError::InvalidInput)
    );
    let elsewhere = Message::Touch {
        output: 4,
        id: 0,
        phase: touch::MOVE,
        x: 0,
        y: 0,
        size: 0,
    };
    assert_eq!(
        e.check_input(&elsewhere),
        Err(EngineError::UnknownOutput(4))
    );
}

#[test]
fn a_gate_opens_with_input_and_an_output_and_checks_as_its_engine() {
    let mut e = crate::testing::connected(
        EngineConfig {
            accept_input: true,
            accept_touch: true,
            ..EngineConfig::default()
        },
        caps::ALL,
    );
    let gate = e.input_gate();
    assert!(!gate.open());
    e.add_output(0, 100, 100, 60_000).unwrap();
    assert!(gate.open());
    // A finger touched through the gate is the engine's to release.
    gate.check(&finger(3, touch::DOWN)).unwrap();
    assert_eq!(gate.check(&finger(3, touch::MOVE)), Ok(()));
    let mut away = finger(4, touch::DOWN);
    if let Message::Touch { output, .. } = &mut away {
        *output = 2;
    }
    assert_eq!(gate.check(&away), Err(EngineError::UnknownOutput(2)));
    assert_eq!(e.release_held().len(), 1);
}

#[test]
fn a_view_only_gate_stays_shut_and_refuses_input() {
    let mut e = crate::testing::connected(EngineConfig::default(), caps::ALL);
    e.add_output(0, 100, 100, 60_000).unwrap();
    let gate = e.input_gate();
    assert!(!gate.open());
    let key = Message::Key {
        key: 30,
        pressed: true,
    };
    assert!(matches!(
        gate.check(&key),
        Err(EngineError::UnexpectedMessage(_))
    ));
}

#[test]
fn a_gate_acknowledges_what_its_engine_accepts() {
    let mut e = connected(false, caps::ALL);
    let gate = e.input_gate();
    assert_eq!(gate.negotiated(), e.negotiated());
    // Nothing committed yet: an acknowledgement of frame 1 ends the link.
    assert!(!gate.acknowledges(0, 1));
    assert!(e.acknowledge(0, 1).is_err());
    e.commit(0, 0).unwrap();
    e.commit(0, 0).unwrap();
    for seq in [0, 1, 2] {
        assert!(gate.acknowledges(0, seq));
        assert_eq!(e.acknowledge(0, seq), Ok(()));
    }
    assert!(!gate.acknowledges(0, 3));
    assert!(e.acknowledge(0, 3).is_err());
    assert!(!gate.acknowledges(1, 0));
    assert!(e.acknowledge(1, 0).is_err());
}
