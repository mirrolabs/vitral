// SPDX-License-Identifier: AGPL-3.0-only
//! The user's hands on the windows: window events turned into protocol
//! input for the output the window shows, with the keys and buttons held
//! remembered, to release them when the windows lose the focus.

use std::collections::BTreeSet;

use vitral_proto::{buttons, Message};
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

use crate::input;

/// The pointer, keys and buttons, across the windows.
#[derive(Debug, Default)]
pub(super) struct Hands {
    /// Pointer position in output pixels, while over a picture.
    pub pointer: Option<(i32, i32)>,
    /// Buttons and keys pressed through the windows.
    buttons: BTreeSet<u32>,
    keys: BTreeSet<u32>,
    /// True while one of the windows has the keyboard focus. Only then does
    /// hovering move the sender's pointer: a window in the background, such
    /// as one on the sending computer itself, must not pull the real
    /// pointer back whenever the mouse passes over it.
    pub focused: bool,
    /// The output and position the pointer was last sent to.
    sent: Option<(u16, i32, i32)>,
}

impl Hands {
    /// Forgets what is held: the sender takes no input now.
    pub fn clear(&mut self) {
        self.pointer = None;
        self.buttons.clear();
        self.keys.clear();
    }

    /// The protocol input that `event` makes, in a window of `window`
    /// pixels showing `output`, a picture of `picture` pixels.
    pub fn translate(
        &mut self,
        event: &WindowEvent,
        output: u16,
        window: (u32, u32),
        picture: (u32, u32),
    ) -> Vec<Message> {
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let at = input::to_output((position.x, position.y), window, picture);
                self.pointer = at;
                self.move_to(at.filter(|_| self.focused), output)
            }
            WindowEvent::CursorLeft { .. } => {
                self.pointer = None;
                Vec::new()
            }
            WindowEvent::MouseInput { state, button, .. } => {
                self.mouse_button(*button, *state == ElementState::Pressed, output)
            }
            WindowEvent::MouseWheel { delta, .. } if self.pointer.is_some() => {
                let (horizontal, vertical) = input::wheel_steps(*delta);
                if horizontal == 0 && vertical == 0 {
                    return Vec::new();
                }
                vec![Message::PointerAxis {
                    horizontal,
                    vertical,
                }]
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state,
                        repeat: false,
                        ..
                    },
                is_synthetic: false,
                ..
            } => self.key(*code, *state == ElementState::Pressed),
            _ => Vec::new(),
        }
    }

    /// A pointer motion to `at` on `output`, unless the sender already has
    /// it there.
    fn move_to(&mut self, at: Option<(i32, i32)>, output: u16) -> Vec<Message> {
        match at {
            Some((x, y)) if self.sent != Some((output, x, y)) => {
                self.sent = Some((output, x, y));
                vec![Message::PointerMotion { output, x, y }]
            }
            _ => Vec::new(),
        }
    }

    /// A button pressed or released. A press counts only over the picture,
    /// a release only for a press that was sent.
    fn mouse_button(&mut self, button: MouseButton, pressed: bool, output: u16) -> Vec<Message> {
        let code = match button {
            MouseButton::Left => buttons::LEFT,
            MouseButton::Right => buttons::RIGHT,
            MouseButton::Middle => buttons::MIDDLE,
            _ => return Vec::new(),
        };
        let send = if pressed {
            self.pointer.is_some() && self.buttons.insert(code)
        } else {
            self.buttons.remove(&code)
        };
        if !send {
            return Vec::new();
        }
        // A click on a window in the background: move there first.
        let mut msgs = if pressed {
            self.move_to(self.pointer, output)
        } else {
            Vec::new()
        };
        msgs.push(Message::PointerButton {
            button: code,
            pressed,
        });
        msgs
    }

    /// A key pressed or released, by its physical position; repeats and
    /// releases of keys never sent are left out.
    fn key(&mut self, code: KeyCode, pressed: bool) -> Vec<Message> {
        let Some(key) = input::evdev(code) else {
            return Vec::new();
        };
        let send = if pressed {
            self.keys.insert(key)
        } else {
            self.keys.remove(&key)
        };
        if send {
            vec![Message::Key { key, pressed }]
        } else {
            Vec::new()
        }
    }

    /// Releases every key and button held: whatever is held when the
    /// windows lose the focus would stay held on the sender.
    pub fn release_all(&mut self) -> Vec<Message> {
        let keys = std::mem::take(&mut self.keys)
            .into_iter()
            .map(|key| Message::Key {
                key,
                pressed: false,
            });
        let buttons =
            std::mem::take(&mut self.buttons)
                .into_iter()
                .map(|button| Message::PointerButton {
                    button,
                    pressed: false,
                });
        keys.chain(buttons).collect()
    }
}
