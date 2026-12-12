// SPDX-License-Identifier: AGPL-3.0-only
//! The checks of a receiver's input, shared by the engine with other
//! threads ([`InputGate`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use vitral_proto::{caps, finger_scroll, pen, touch, Message};

use crate::EngineError;

/// Input event codes are below this (the kernel's `KEY_CNT`).
const INPUT_CODES: u32 = 0x300;
/// The most keys and buttons a receiver may hold at once.
pub(crate) const MAX_HELD: usize = 64;
/// The most fingers a receiver may touch with at once.
pub(crate) const MAX_TOUCHING: usize = 10;

/// A key or pointer button the receiver holds down, by its Linux input
/// event code. Buttons sort before keys, so they are released first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Held {
    Button(u32),
    Key(u32),
}

/// What an engine checks its receiver's input against, and what that
/// input holds down: one gate, shared by the engine and every handle that
/// [`crate::Engine::input_gate`] gives. A thread other than the engine's
/// checks input through it exactly as [`crate::Engine::check_input`] does.
#[derive(Clone, Default)]
pub struct InputGate {
    inner: Arc<Mutex<Gate>>,
}

/// The gate's state: what was negotiated, the outputs declared, and what
/// the receiver holds.
#[derive(Default)]
struct Gate {
    /// Features both peers announced; `None` until the receiver's `Hello`.
    negotiated: Option<u32>,
    /// Features of the second word both peers announced (`caps::more`).
    more: u32,
    /// The outputs declared, each with the sequence number of the last
    /// frame committed on it.
    outputs: BTreeMap<u16, u64>,
    /// Keys and buttons the receiver holds down.
    held: BTreeSet<Held>,
    /// The fingers touching, by their id, with the output they touch.
    touching: BTreeMap<u32, u16>,
    /// The output the receiver's pen is near or on, while it is in range.
    pen: Option<u16>,
    /// The output a finger scrolls, from its first move until it lifts.
    scrolling: Option<u16>,
}

impl InputGate {
    /// The gate's state. A thread that panicked while holding it left it
    /// whole, since each change is a single insertion or removal.
    fn lock(&self) -> MutexGuard<'_, Gate> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Records the features the greetings negotiated.
    pub(crate) fn set_negotiated(&self, negotiated: u32) {
        self.lock().negotiated = Some(negotiated);
    }

    /// Records the features of the second word negotiated.
    pub(crate) fn set_more(&self, more: u32) {
        self.lock().more = more;
    }

    /// Records a declared output.
    pub(crate) fn add_output(&self, output: u16) {
        self.lock().outputs.entry(output).or_insert(0);
    }

    /// Records that frame `seq` of `output` was committed.
    pub(crate) fn committed(&self, output: u16, seq: u64) {
        if let Some(sent) = self.lock().outputs.get_mut(&output) {
            *sent = seq;
        }
    }

    /// True if the engine accepts an acknowledgement of frame `seq` of
    /// `output` whenever it takes it ([`crate::Engine::acknowledge`]): the
    /// output is declared and the frame was committed. Outputs are never
    /// taken back and frames only added, so what is true now stays true.
    pub fn acknowledges(&self, output: u16, seq: u64) -> bool {
        self.lock()
            .outputs
            .get(&output)
            .is_some_and(|&sent| seq <= sent)
    }

    /// The features both peers announced, once the receiver greeted.
    pub fn negotiated(&self) -> Option<u32> {
        self.lock().negotiated
    }

    /// True once the receiver may send input and an output is declared:
    /// from then on, input that [`InputGate::check`] passes is played.
    pub fn open(&self) -> bool {
        let gate = self.lock();
        gate.negotiated.is_some_and(|n| n & caps::INPUT != 0) && !gate.outputs.is_empty()
    }

    /// Checks an input message from the receiver before the sender acts on
    /// it, as [`crate::Engine::check_input`] describes.
    pub fn check(&self, msg: &Message) -> Result<(), EngineError> {
        self.lock().check(msg)
    }

    /// The input that releases everything the receiver still holds
    /// ([`crate::Engine::release_held`]).
    pub(crate) fn release_held(&self) -> Vec<Message> {
        self.lock().release_held()
    }
}

impl Gate {
    fn check(&mut self, msg: &Message) -> Result<(), EngineError> {
        let negotiated = self.negotiated.ok_or(EngineError::NotConnected)?;
        if !msg.is_input() || negotiated & caps::INPUT == 0 {
            return Err(EngineError::UnexpectedMessage(msg.kind()));
        }
        let (held, pressed) = match *msg {
            Message::Touch {
                output, id, phase, ..
            } => return self.check_touch(negotiated, output, id, phase),
            Message::Pen { output, phase, .. } => return self.check_pen(negotiated, output, phase),
            Message::FingerScroll { output, phase, .. } => {
                return self.check_finger_scroll(negotiated, output, phase);
            }
            Message::Text { .. } if negotiated & caps::TEXT == 0 => {
                return Err(EngineError::UnexpectedMessage("text"));
            }
            Message::PointerMotion { output, .. } => return self.known(output),
            Message::Key { key, pressed } => (Held::Key(key), pressed),
            Message::PointerButton { button, pressed } => (Held::Button(button), pressed),
            _ => return Ok(()),
        };
        let (Held::Key(code) | Held::Button(code)) = held;
        if code >= INPUT_CODES {
            return Err(EngineError::InvalidInput);
        }
        if !pressed {
            self.held.remove(&held);
        } else if self.held.len() < MAX_HELD {
            self.held.insert(held);
        } else if !self.held.contains(&held) {
            return Err(EngineError::InvalidInput);
        }
        Ok(())
    }

    /// Fails unless `output` was declared.
    fn known(&self, output: u16) -> Result<(), EngineError> {
        if !self.outputs.contains_key(&output) {
            return Err(EngineError::UnknownOutput(output));
        }
        Ok(())
    }

    /// Checks a finger: touch must have been negotiated, the output must be
    /// known, and at most [`MAX_TOUCHING`] fingers may touch at once. A
    /// finger that moves or lifts without having touched passes; the sender
    /// ignores it.
    fn check_touch(
        &mut self,
        negotiated: u32,
        output: u16,
        id: u32,
        phase: u8,
    ) -> Result<(), EngineError> {
        if negotiated & caps::TOUCH == 0 {
            return Err(EngineError::UnexpectedMessage("touch"));
        }
        self.known(output)?;
        match phase {
            touch::DOWN => {
                if self.touching.len() >= MAX_TOUCHING && !self.touching.contains_key(&id) {
                    return Err(EngineError::InvalidInput);
                }
                self.touching.insert(id, output);
            }
            touch::UP | touch::CANCEL => {
                self.touching.remove(&id);
            }
            _ => {}
        }
        Ok(())
    }

    /// Checks a pen: input and the pen (second word of features) must have
    /// been negotiated, and the output must be known. The decoder already
    /// checked its values.
    fn check_pen(&mut self, negotiated: u32, output: u16, phase: u8) -> Result<(), EngineError> {
        if negotiated & caps::INPUT == 0 || self.more & caps::more::PEN == 0 {
            return Err(EngineError::UnexpectedMessage("pen"));
        }
        self.known(output)?;
        self.pen = (phase != pen::OUT).then_some(output);
        Ok(())
    }

    /// Checks a finger's scrolling: input and finger scrolling (second word
    /// of features) must have been negotiated, and the output must be
    /// known. The decoder already checked its phase.
    fn check_finger_scroll(
        &mut self,
        negotiated: u32,
        output: u16,
        phase: u8,
    ) -> Result<(), EngineError> {
        if negotiated & caps::INPUT == 0 || self.more & caps::more::FINGER_SCROLL == 0 {
            return Err(EngineError::UnexpectedMessage("finger-scroll"));
        }
        self.known(output)?;
        self.scrolling = (phase == finger_scroll::MOVE).then_some(output);
        Ok(())
    }

    fn release_held(&mut self) -> Vec<Message> {
        let fingers = std::mem::take(&mut self.touching)
            .into_iter()
            .map(|(id, output)| Message::Touch {
                output,
                id,
                phase: touch::CANCEL,
                x: 0,
                y: 0,
                size: 0,
            });
        std::mem::take(&mut self.held)
            .into_iter()
            .map(|held| match held {
                Held::Key(key) => Message::Key {
                    key,
                    pressed: false,
                },
                Held::Button(button) => Message::PointerButton {
                    button,
                    pressed: false,
                },
            })
            .chain(fingers)
            .chain(self.scrolling.take().map(|output| Message::FingerScroll {
                output,
                phase: finger_scroll::END,
                horizontal: 0,
                vertical: 0,
            }))
            .chain(self.pen.take().map(|output| Message::Pen {
                output,
                phase: pen::OUT,
                x: 0,
                y: 0,
                pressure: 0,
                tilt_x: 0,
                tilt_y: 0,
                twist: 0,
                buttons: 0,
            }))
            .collect()
    }
}
