// SPDX-License-Identifier: AGPL-3.0-only
//! Fingers sent as they are, to a computer that takes them as a touch screen
//! (`caps::TOUCH`, Windows): its programs get touches, with their own
//! scrolling, zoom and touch keyboard, as on a tablet. Elsewhere fingers
//! become a mouse's clicks and wheel ([`crate::touch`]). A finger's tremble
//! is kept out of its taps ([`crate::tap_slop`]).

use std::collections::BTreeMap;

use vitral_proto::{touch, Message};
use web_sys::PointerEvent;

use super::Page;
use crate::convert;
use crate::tap_slop::Still;

/// The most fingers sent at once, as the computer takes them.
const MOST: usize = 10;
/// The id of a tap made for a finger held back (on an enlarged picture);
/// browsers' ids are small.
const TAP_ID: u32 = u32::MAX - 1;

/// A finger on the picture: where it was last said to be on the output,
/// and whether it left the slop of where it touched.
#[derive(Debug, Clone, Copy)]
struct Finger {
    at: (i32, i32),
    still: Still,
}

/// The fingers on the picture, by the browser's pointer id.
#[derive(Debug, Default)]
pub(super) struct Fingers {
    /// True when the computer takes fingers.
    pub(super) taken: bool,
    at: BTreeMap<i32, Finger>,
}

impl Fingers {
    /// The session ended, or a new one started: no finger touches.
    pub(super) fn reset(&mut self, taken: bool) {
        self.taken = taken;
        self.at.clear();
    }
}

impl Page {
    /// Sends the finger of `e` doing `phase`, if the computer takes fingers;
    /// true then, whether it was sent or not, and the event is handled. A
    /// finger that leaves the picture stays where it last was on it; one
    /// that trembles stays where it touched ([`Still`]).
    pub(super) fn finger(&mut self, e: &PointerEvent, phase: u8) -> bool {
        if !self.fingers.taken || e.pointer_type() != "touch" {
            return false;
        }
        let (Some(output), true) = (self.output, self.input_enabled) else {
            return true;
        };
        let id = e.pointer_id();
        let rect = self.canvas.get_bounding_client_rect();
        let at = convert::to_output_within(
            (
                f64::from(e.client_x()) - rect.left(),
                f64::from(e.client_y()) - rect.top(),
            ),
            (rect.width(), rect.height()),
            self.size,
            super::input::FINGER_REACH,
        );
        let (x, y) = match phase {
            touch::DOWN => {
                let Some(at) = at.filter(|_| self.fingers.at.len() < MOST) else {
                    return true;
                };
                let still = Still::new(at);
                self.fingers.at.insert(id, Finger { at, still });
                at
            }
            touch::MOVE => {
                let scale = convert::shown_scale((rect.width(), rect.height()), self.size);
                let (Some(at), Some(finger)) = (at, self.fingers.at.get_mut(&id)) else {
                    return true;
                };
                let at = finger.still.place(at, scale);
                if at == finger.at {
                    return true;
                }
                finger.at = at;
                at
            }
            _ => {
                let Some(last) = self.fingers.at.remove(&id) else {
                    return true;
                };
                last.at
            }
        };
        let size = self.finger_size_in_rect(e, (rect.width(), rect.height()));
        self.send(&[Message::Touch {
            output,
            // The browser's ids are not negative; the sender gives its own.
            id: id as u32,
            phase,
            x,
            y,
            size,
        }]);
        true
    }

    /// A finger that touches `at` and lifts, as a tap.
    pub(super) fn tap_finger(&mut self, (x, y): (i32, i32)) {
        let (Some(output), true) = (self.output, self.input_enabled) else {
            return;
        };
        let finger = |phase| Message::Touch {
            output,
            id: TAP_ID,
            phase,
            x,
            y,
            size: 0,
        };
        self.send(&[finger(touch::DOWN), finger(touch::UP)]);
    }

    /// Takes back the finger `id` from the computer, if it touches there:
    /// what it began has no effect.
    pub(super) fn take_back_finger(&mut self, id: i32) {
        let (Some(output), Some(finger)) = (self.output, self.fingers.at.remove(&id)) else {
            return;
        };
        let (x, y) = finger.at;
        self.send(&[Message::Touch {
            output,
            id: id as u32,
            phase: touch::CANCEL,
            x,
            y,
            size: 0,
        }]);
    }

    /// Clears ghost touches left behind by a missed `pointerup`/`pointercancel`
    /// whenever a brand-new primary touch gesture begins.
    pub(super) fn clear_stale_primary_touch(&mut self, id: i32) {
        let stale_fingers = self.fingers.at.keys().any(|&k| k != id);
        if stale_fingers {
            self.cancel_all_fingers();
        }
        if self.zoom.has_fingers() {
            self.zoom.clear_fingers();
        }
    }

    /// Cancels every active finger on the computer when the page loses focus
    /// (for example when pulling down the notification shade mid-scroll).
    pub(super) fn cancel_all_fingers(&mut self) {
        let active = std::mem::take(&mut self.fingers.at);
        let Some(output) = self.output else {
            return;
        };
        if active.is_empty() {
            return;
        }
        let messages: Vec<Message> = active
            .into_iter()
            .map(|(id, finger)| Message::Touch {
                output,
                id: id as u32,
                phase: touch::CANCEL,
                x: finger.at.0,
                y: finger.at.1,
                size: 0,
            })
            .collect();
        self.send(&messages);
    }

    /// How many output pixels across the finger of `e` touches, as the
    /// browser measures it; 0 when it does not. Reuses the already-measured
    /// canvas rect to avoid a duplicate layout read per touch move.
    fn finger_size_in_rect(&self, e: &PointerEvent, shown: (f64, f64)) -> u16 {
        let Some(scale) = convert::shown_scale(shown, self.size) else {
            return 0;
        };
        let across = f64::from(e.width().max(e.height())) / scale;
        // Browsers that do not measure fingers say 1.
        if across.is_finite() && e.width() > 1 {
            across.round().clamp(0.0, f64::from(u16::MAX)) as u16
        } else {
            0
        }
    }
}
