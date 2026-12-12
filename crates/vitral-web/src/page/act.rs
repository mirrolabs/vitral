// SPDX-License-Identifier: AGPL-3.0-only
//! What a finger does ([`crate::touch`]), sent to the computer: the
//! pointer's moves, buttons and keys, and the wheel, or the page's own
//! fling; or, where the computer takes it, a finger's scrolling.

use vitral_proto::{finger_scroll, Message};

use super::Page;
use crate::touch::Act;

impl Page {
    /// Sends what a touch does.
    pub(super) fn act(&mut self, acts: &[Act]) {
        let Some(output) = self.output else {
            return;
        };
        if !self.input_enabled {
            return;
        }
        let mut messages = Vec::new();
        for act in acts {
            match *act {
                Act::Move(x, y) => {
                    self.pointer = Some((x, y));
                    messages.push(Message::PointerMotion { output, x, y });
                }
                Act::Press(button) => {
                    self.buttons.insert(button);
                    messages.push(Message::PointerButton {
                        button,
                        pressed: true,
                    });
                }
                Act::Release(button) => {
                    self.buttons.remove(&button);
                    messages.push(Message::PointerButton {
                        button,
                        pressed: false,
                    });
                }
                Act::Key(key, pressed) => messages.push(Message::Key { key, pressed }),
                Act::Wheel(horizontal, vertical) => messages.push(Message::PointerAxis {
                    horizontal,
                    vertical,
                }),
                Act::Fling(x, y) => self.start_fling((x, y)),
                Act::Scroll(x, y) => messages.push(Message::FingerScroll {
                    output,
                    phase: finger_scroll::MOVE,
                    horizontal: in_units(x),
                    vertical: in_units(y),
                }),
                Act::ScrollEnd => messages.push(Message::FingerScroll {
                    output,
                    phase: finger_scroll::END,
                    horizontal: 0,
                    vertical: 0,
                }),
            }
        }
        if !messages.is_empty() {
            self.send(&messages);
        }
    }
}

/// A distance in output pixels, in 1/[`finger_scroll::UNIT`] of them.
fn in_units(pixels: f64) -> i32 {
    (pixels * f64::from(finger_scroll::UNIT)).round() as i32
}
