// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`crate::Message::FingerScroll`] on the wire.

use super::super::*;
use crate::{caps, finger_scroll, Message};

fn sample(phase: u8, horizontal: i32, vertical: i32) -> Message {
    Message::FingerScroll {
        output: 3,
        phase,
        horizontal,
        vertical,
    }
}

#[test]
fn a_finger_scroll_round_trips_in_twelve_bytes() {
    let msg = sample(finger_scroll::MOVE, -12 * finger_scroll::UNIT, 77);
    let bytes = encode(&msg);
    // Type, output, phase, horizontal, vertical.
    assert_eq!(bytes.len(), 1 + 2 + 1 + 4 + 4);
    assert_eq!(bytes[0], 0x58);
    assert_eq!(decode(&bytes), Ok(msg));
    for (h, v) in [(i32::MIN, i32::MAX), (0, 0)] {
        for phase in 0..=finger_scroll::LAST {
            let msg = sample(phase, h, v);
            assert_eq!(decode(&encode(&msg)), Ok(msg));
        }
    }
}

#[test]
fn an_unknown_phase_is_refused() {
    for phase in [finger_scroll::LAST + 1, u8::MAX] {
        assert_eq!(
            decode(&encode(&sample(phase, 0, 0))),
            Err(DecodeError::Invalid("unknown finger scroll phase"))
        );
    }
}

#[test]
fn a_finger_scroll_is_input_of_the_second_word() {
    let msg = sample(finger_scroll::END, 0, 0);
    assert!(msg.is_input());
    assert_eq!(msg.kind(), "finger-scroll");
    assert!(caps::more::names(caps::more::FINGER_SCROLL) == ["finger-scroll"]);
    assert_ne!(caps::more::ALL & caps::more::FINGER_SCROLL, 0);
}
