// SPDX-License-Identifier: AGPL-3.0-only
//! Bytes of the messages a receiver sends about its user: pointer, keys,
//! fingers, a finger's scrolling, pen, typed text, and diagnostic lines.

use super::{ty, DecodeError, In, Out};
use crate::{finger_scroll, pen, touch, Message, MAX_TEXT};

/// Writes `msg` if it belongs to this group; returns false otherwise.
pub(super) fn encode(o: &mut Out, msg: &Message) -> bool {
    match msg {
        Message::PointerMotion { output, x, y } => {
            o.u8(ty::POINTER_MOTION);
            o.u16(*output);
            o.i32(*x);
            o.i32(*y);
        }
        Message::PointerButton { button, pressed } => {
            o.u8(ty::POINTER_BUTTON);
            o.u32(*button);
            o.bool(*pressed);
        }
        Message::PointerAxis {
            horizontal,
            vertical,
        } => {
            o.u8(ty::POINTER_AXIS);
            o.i32(*horizontal);
            o.i32(*vertical);
        }
        Message::Key { key, pressed } => {
            o.u8(ty::KEY);
            o.u32(*key);
            o.bool(*pressed);
        }
        Message::Touch {
            output,
            id,
            phase,
            x,
            y,
            size,
        } => {
            o.u8(ty::TOUCH);
            o.u16(*output);
            o.u32(*id);
            o.u8(*phase);
            o.i32(*x);
            o.i32(*y);
            o.u16(*size);
        }
        Message::FingerScroll {
            output,
            phase,
            horizontal,
            vertical,
        } => {
            o.u8(ty::FINGER_SCROLL);
            o.u16(*output);
            o.u8(*phase);
            o.i32(*horizontal);
            o.i32(*vertical);
        }
        Message::Pen {
            output,
            phase,
            x,
            y,
            pressure,
            tilt_x,
            tilt_y,
            twist,
            buttons,
        } => {
            o.u8(ty::PEN);
            o.u16(*output);
            o.u8(*phase);
            o.i32(*x);
            o.i32(*y);
            o.u16(*pressure);
            o.bytes(&tilt_x.to_le_bytes());
            o.bytes(&tilt_y.to_le_bytes());
            o.u16(*twist);
            o.u8(*buttons);
        }
        Message::Text { text } => {
            o.u8(ty::TEXT);
            o.text_u16(text, MAX_TEXT);
        }
        Message::Report { text } => {
            o.u8(ty::REPORT);
            o.text_u16(text, MAX_TEXT);
        }
        _ => return false,
    }
    true
}

/// Reads a message of type `kind` after its type byte, if it belongs to
/// this group; `Ok(None)` otherwise.
pub(super) fn decode(kind: u8, i: &mut In<'_>) -> Result<Option<Message>, DecodeError> {
    Ok(Some(match kind {
        ty::POINTER_MOTION => Message::PointerMotion {
            output: i.u16()?,
            x: i.i32()?,
            y: i.i32()?,
        },
        ty::POINTER_BUTTON => Message::PointerButton {
            button: i.u32()?,
            pressed: i.bool()?,
        },
        ty::POINTER_AXIS => Message::PointerAxis {
            horizontal: i.i32()?,
            vertical: i.i32()?,
        },
        ty::KEY => Message::Key {
            key: i.u32()?,
            pressed: i.bool()?,
        },
        ty::TOUCH => {
            let output = i.u16()?;
            let id = i.u32()?;
            let phase = i.u8()?;
            if phase > touch::LAST {
                return Err(DecodeError::Invalid("unknown touch phase"));
            }
            Message::Touch {
                output,
                id,
                phase,
                x: i.i32()?,
                y: i.i32()?,
                size: i.u16()?,
            }
        }
        ty::FINGER_SCROLL => {
            let (output, phase) = (i.u16()?, i.u8()?);
            if phase > finger_scroll::LAST {
                return Err(DecodeError::Invalid("unknown finger scroll phase"));
            }
            Message::FingerScroll {
                output,
                phase,
                horizontal: i.i32()?,
                vertical: i.i32()?,
            }
        }
        ty::PEN => {
            let (output, phase, x, y) = (i.u16()?, i.u8()?, i.i32()?, i.i32()?);
            let pressure = i.u16()?;
            let (tilt_x, tilt_y) = (i.i8()?, i.i8()?);
            let (twist, buttons) = (i.u16()?, i.u8()?);
            if !pen::valid(phase, tilt_x, tilt_y, twist, buttons) {
                return Err(DecodeError::Invalid("pen"));
            }
            Message::Pen {
                output,
                phase,
                x,
                y,
                pressure,
                tilt_x,
                tilt_y,
                twist,
                buttons,
            }
        }
        ty::TEXT => Message::Text { text: text(i)? },
        ty::REPORT => Message::Report { text: text(i)? },
        _ => return Ok(None),
    }))
}

/// Reads the text of `Text` or `Report`, its length first as a `u16`.
fn text(i: &mut In<'_>) -> Result<String, DecodeError> {
    let len = usize::from(i.u16()?);
    i.text(len, "text", crate::valid_text)
}
