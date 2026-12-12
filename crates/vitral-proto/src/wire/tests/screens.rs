// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`crate::Message::Screens`] on the wire.

use super::super::*;
use crate::{caps, placement_order, Message, Screen, MAX_SCREENS};

fn screen(id: u16, width: u32, x: i32) -> Screen {
    Screen {
        id,
        width,
        height: 1080,
        scale: 100,
        x,
        y: 0,
    }
}

#[test]
fn screens_round_trip() {
    let two = Message::Screens {
        screens: vec![
            screen(0, 1920, 0),
            Screen {
                id: 1,
                width: 3840,
                height: 2160,
                scale: 200,
                x: -3840,
                y: -120,
            },
        ],
    };
    let bytes = encode(&two);
    // Type, count, then 20 bytes a screen.
    assert_eq!(bytes.len(), 2 + 2 * 20);
    assert_eq!(decode(&bytes), Ok(two));
    let most = Message::Screens {
        screens: (0..MAX_SCREENS as u16)
            .map(|i| screen(i, 800, i32::from(i) * 800))
            .collect(),
    };
    assert_eq!(decode(&encode(&most)), Ok(most));
    assert_eq!(caps::names(caps::SCREENS), ["screens"]);
    assert_eq!(caps::SCREENS, 1 << 23);
}

#[test]
fn screens_out_of_bounds_are_refused() {
    let refused = |screens: Vec<Screen>| decode(&encode(&Message::Screens { screens })).is_err();
    assert!(refused(Vec::new()), "no screen");
    let seventeen = (0..=MAX_SCREENS as u16)
        .map(|i| screen(i, 800, 0))
        .collect();
    assert!(refused(seventeen), "more than the most");
    assert!(refused(vec![screen(0, 0, 0)]), "an empty screen");
    assert!(refused(vec![screen(0, 16_385, 0)]), "a screen too wide");
    assert!(
        refused(vec![screen(3, 800, 0), screen(3, 800, 800)]),
        "one name twice"
    );
    let mut small = screen(0, 800, 0);
    small.scale = 49;
    assert!(refused(vec![small]), "a scale below 50 %");
    small.scale = 401;
    assert!(refused(vec![small]), "a scale above 400 %");
    // A count that says more than follows.
    let mut bytes = encode(&Message::Screens {
        screens: vec![screen(0, 800, 0)],
    });
    bytes[1] = 2;
    assert_eq!(decode(&bytes), Err(DecodeError::Truncated));
}

#[test]
fn screens_are_placed_from_the_main_one_rightwards() {
    let main = screen(2, 1920, 0);
    let left = screen(5, 1280, -1280);
    let right = screen(1, 1024, 1920);
    let order = placement_order(&[main, right, left]);
    assert_eq!(order, [main, left, right]);
    assert!(placement_order(&[]).is_empty());
}
