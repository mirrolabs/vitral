// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`crate::Message::Pen`] on the wire.

use super::super::*;
use crate::{caps, pen, Message};

fn sample(phase: u8, tilt_x: i8, tilt_y: i8, twist: u16, buttons: u8) -> Message {
    Message::Pen {
        output: 2,
        phase,
        x: 1919,
        y: 0,
        pressure: pen::MAX_PRESSURE,
        tilt_x,
        tilt_y,
        twist,
        buttons,
    }
}

#[test]
fn a_pen_round_trips_in_nineteen_bytes() {
    let msg = sample(pen::DOWN, 30, -12, 270, pen::BARREL);
    let bytes = encode(&msg);
    // Type, output, phase, x, y, pressure, two tilts, twist, buttons.
    assert_eq!(bytes.len(), 1 + 2 + 1 + 4 + 4 + 2 + 1 + 1 + 2 + 1);
    assert_eq!(bytes[0], 0x5f);
    assert_eq!(decode(&bytes), Ok(msg));
    assert!(caps::more::names(caps::more::PEN) == ["pen"]);
    assert_ne!(caps::more::ALL & caps::more::PEN, 0);
}

#[test]
fn every_phase_and_the_edges_of_every_range_round_trip() {
    for phase in 0..=pen::LAST {
        for (tilt_x, tilt_y) in [(-90, 90), (90, -90), (0, 0)] {
            for twist in [0, pen::MAX_TWIST] {
                for buttons in 0..=pen::BUTTONS {
                    let msg = sample(phase, tilt_x, tilt_y, twist, buttons);
                    assert_eq!(decode(&encode(&msg)), Ok(msg));
                }
            }
        }
    }
}

#[test]
fn a_pen_out_of_its_ranges_is_refused() {
    let refused = |msg: Message| {
        assert_eq!(
            decode(&encode(&msg)),
            Err(DecodeError::Invalid("pen")),
            "{msg:?}"
        );
    };
    refused(sample(pen::LAST + 1, 0, 0, 0, 0));
    refused(sample(u8::MAX, 0, 0, 0, 0));
    refused(sample(pen::MOVE, 91, 0, 0, 0));
    refused(sample(pen::MOVE, 0, -91, 0, 0));
    refused(sample(pen::MOVE, i8::MIN, 0, 0, 0));
    refused(sample(pen::MOVE, 0, 0, pen::MAX_TWIST + 1, 0));
    refused(sample(pen::MOVE, 0, 0, u16::MAX, 0));
    refused(sample(pen::MOVE, 0, 0, 0, 1 << 2));
    refused(sample(pen::MOVE, 0, 0, 0, u8::MAX));
}

#[test]
fn a_pen_is_input_and_only_touches_down_or_moving() {
    assert!(sample(pen::HOVER, 0, 0, 0, 0).is_input());
    assert_eq!(sample(pen::OUT, 0, 0, 0, 0).kind(), "pen");
    let touching: Vec<u8> = (0..=pen::LAST).filter(|&p| pen::touches(p)).collect();
    assert_eq!(touching, [pen::DOWN, pen::MOVE]);
}
