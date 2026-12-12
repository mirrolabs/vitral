// SPDX-License-Identifier: AGPL-3.0-only
//! Input from the receiver, delivered to the window under the pointer.

use smithay::backend::input::{Axis, AxisSource, ButtonState, KeyState};
use smithay::input::keyboard::{FilterResult, Keycode};
use smithay::input::pointer::{AxisFrame, ButtonEvent, MotionEvent};
use smithay::utils::{Serial, SERIAL_COUNTER};
use vitral_proto::Message;

use super::window::{Kind, Move, Window};
use super::App;

impl App {
    /// The topmost window under (`x`, `y`): popups first, then top-levels
    /// from the top down.
    pub(super) fn window_at(&self, x: f64, y: f64) -> Option<usize> {
        let popups = self
            .windows
            .iter()
            .enumerate()
            .filter(|(_, w)| w.is_popup());
        let toplevels = self
            .windows
            .iter()
            .enumerate()
            .filter(|(_, w)| !w.is_popup());
        popups
            .rev()
            .chain(toplevels.rev())
            .find(|(_, w)| w.contains(x, y))
            .map(|(i, _)| i)
    }

    /// Places popups next to their parents, which may have moved.
    pub(super) fn place_popups(&mut self) {
        for i in 0..self.windows.len() {
            let Kind::Popup { parent, offset, .. } = &self.windows[i].kind else {
                continue;
            };
            let origin = self
                .windows
                .iter()
                .find(|w| w.surface() == parent)
                .map(|w| (w.x, w.y));
            if let Some((px, py)) = origin {
                let (ox, oy) = *offset;
                self.windows[i].x = px + ox;
                self.windows[i].y = py + oy;
            }
        }
    }

    /// Delivers one input event from the receiver.
    pub(super) fn handle_input(&mut self, msg: Message) {
        match msg {
            Message::PointerMotion { x, y, .. } => self.pointer_motion(f64::from(x), f64::from(y)),
            Message::PointerButton { button, pressed } => self.pointer_button(button, pressed),
            Message::PointerAxis {
                horizontal,
                vertical,
            } => self.pointer_axis(horizontal, vertical),
            Message::Key { key, pressed } => self.key(key, pressed),
            _ => {}
        }
    }

    /// Moves the pointer to (`x`, `y`), dragging the window being moved, and
    /// gives the pointer to the window under it.
    fn pointer_motion(&mut self, x: f64, y: f64) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        if let Some(Move {
            surface,
            pointer: (px, py),
            window: (wx, wy),
        }) = self.moving.clone()
        {
            if let Some(w) = self.window_mut(&surface) {
                w.x = wx.saturating_add((x - px).round() as i32);
                w.y = wy.saturating_add((y - py).round() as i32);
            }
        }
        let focus = self.window_at(x, y).map(|i| {
            let w = &self.windows[i];
            // Surface coordinates start before the window geometry.
            let origin = (f64::from(w.x - w.geo_x), f64::from(w.y - w.geo_y));
            (w.surface().clone(), origin.into())
        });
        let event = MotionEvent {
            location: (x, y).into(),
            serial: SERIAL_COUNTER.next_serial(),
            time: self.time_ms(),
        };
        pointer.motion(self, focus, &event);
        pointer.frame(self);
    }

    /// Presses or releases a button. A press closes the open popups unless
    /// it lands on one, and raises the window under the pointer.
    fn pointer_button(&mut self, button: u32, pressed: bool) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let serial = SERIAL_COUNTER.next_serial();
        if pressed {
            let location = pointer.current_location();
            let hit = self.window_at(location.x, location.y);
            if !hit.is_some_and(|i| self.windows[i].is_popup()) {
                self.close_popups();
            }
            if let Some(i) = hit.filter(|&i| !self.windows[i].is_popup()) {
                self.raise(i, serial);
            }
        } else {
            self.moving = None;
        }
        let state = if pressed {
            ButtonState::Pressed
        } else {
            ButtonState::Released
        };
        let event = ButtonEvent {
            serial,
            time: self.time_ms(),
            button,
            state,
        };
        pointer.button(self, &event);
        pointer.frame(self);
    }

    /// Closes every open popup, as a click outside a menu does.
    fn close_popups(&self) {
        for w in &self.windows {
            if let Kind::Popup { popup, .. } = &w.kind {
                popup.send_popup_done();
            }
        }
    }

    /// Puts top-level window `i` above the others, below the popups, and
    /// gives it the keyboard.
    fn raise(&mut self, i: usize, serial: Serial) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let w = self.windows.remove(i);
        let first_popup = self
            .windows
            .iter()
            .position(Window::is_popup)
            .unwrap_or(self.windows.len());
        let surface = w.surface().clone();
        self.windows.insert(first_popup, w);
        keyboard.set_focus(self, Some(surface), serial);
    }

    /// Scrolls by wheel steps, in 1/120 of a step.
    fn pointer_axis(&mut self, horizontal: i32, vertical: i32) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let mut frame = AxisFrame::new(self.time_ms()).source(AxisSource::Wheel);
        // One wheel step (120) scrolls about 15 pixels.
        for (axis, v120) in [(Axis::Horizontal, horizontal), (Axis::Vertical, vertical)] {
            if v120 != 0 {
                frame = frame
                    .value(axis, f64::from(v120) * 15.0 / 120.0)
                    .v120(axis, v120);
            }
        }
        pointer.axis(self, frame);
        pointer.frame(self);
    }

    /// Presses or releases a key, by Linux input code.
    fn key(&mut self, key: u32, pressed: bool) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let state = if pressed {
            KeyState::Pressed
        } else {
            KeyState::Released
        };
        // XKB key codes are Linux input codes plus 8.
        keyboard.input::<(), _>(
            self,
            Keycode::new(key.saturating_add(8)),
            state,
            SERIAL_COUNTER.next_serial(),
            self.time_ms(),
            |_, _, _| FilterResult::Forward,
        );
    }
}
