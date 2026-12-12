// SPDX-License-Identifier: AGPL-3.0-only
//! Messages of the window list and of a receiver's input, for the harnesses
//! of `random.rs`.

use vitral_proto::{caps, pen, Message};

use super::Rng;

/// A valid window list: up to 4 screens, one of them maybe the device's,
/// and up to 8 windows with short titles, some on no screen.
pub fn window_list(r: &mut Rng) -> Message {
    let text = |r: &mut Rng, max: usize| -> String {
        let len = r.below(max + 1);
        (0..len).map(|_| ['a', 'é', ' ', '·'][r.below(4)]).collect()
    };
    let count = r.below(5);
    let here = r.below(count + 1);
    let screens = (0..count)
        .map(|i| vitral_proto::ListedScreen {
            name: text(r, 8),
            shown_on: text(r, 8),
            here: i == here,
            primary: i == 0,
            own: i == count - 1,
        })
        .collect();
    let windows = (0..r.below(9) as u32)
        .map(|id| vitral_proto::ListedWindow {
            id: id * 7,
            title: text(r, 16),
            app: text(r, 8),
            screen: match r.below(count + 1) {
                n if n == count => vitral_proto::NO_SCREEN,
                n => n as u8,
            },
            minimized: r.below(2) == 0,
            elevated: r.below(2) == 0,
        })
        .collect();
    Message::WindowList { screens, windows }
}

/// A receiver's input, a pen's mostly, valid or not.
pub fn input_of(r: &mut Rng) -> Message {
    let phase = r.below(usize::from(pen::LAST) + 1) as u8;
    match r.below(8) {
        0 => Message::Touch {
            output: r.below(3) as u16,
            id: r.below(3) as u32,
            phase: r.below(4) as u8,
            x: r.next() as i32,
            y: r.next() as i32,
            size: r.next() as u16,
        },
        1 => Message::Key {
            key: r.below(0x310) as u32,
            pressed: r.below(2) == 0,
        },
        2 => Message::FingerScroll {
            output: r.below(3) as u16,
            phase: r.below(3) as u8,
            horizontal: r.next() as i32,
            vertical: r.next() as i32,
        },
        _ => Message::Pen {
            output: r.below(3) as u16,
            phase,
            x: r.next() as i32,
            y: r.next() as i32,
            pressure: r.next() as u16,
            tilt_x: (r.below(181) as i32 - 90) as i8,
            tilt_y: (r.below(181) as i32 - 90) as i8,
            twist: r.below(360) as u16,
            buttons: r.below(4) as u8,
        },
    }
}

/// The bytes of a receiver's second word of features, where `offered`
/// announces one (`caps::MORE`): a pen, mostly, or anything.
pub fn second_word(r: &mut Rng, offered: u32) -> Vec<u8> {
    if offered & caps::MORE == 0 {
        return Vec::new();
    }
    let more = if r.below(8) == 0 {
        r.next() as u32
    } else {
        caps::more::ALL
    };
    more.to_le_bytes().to_vec()
}
