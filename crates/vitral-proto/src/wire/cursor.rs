// SPDX-License-Identifier: AGPL-3.0-only
//! Bytes of the cursor messages: picture, density, shape, position, the
//! cursor lane's key, and the text cursor.

use super::{ty, DecodeError, In, Out};
use crate::{Message, MAX_CURSOR_DENSITY};

/// The largest width or height of a cursor picture, in pixels.
const MAX_CURSOR: u16 = 256;

/// Writes `msg` if it belongs to this group; returns false otherwise.
pub(super) fn encode(o: &mut Out, msg: &Message) -> bool {
    match msg {
        Message::CursorImage {
            width,
            height,
            hot_x,
            hot_y,
            pixels,
        } => {
            o.reserve(pixels.len() * 4 + 9);
            o.u8(ty::CURSOR_IMAGE);
            o.u16(*width);
            o.u16(*height);
            o.u16(*hot_x);
            o.u16(*hot_y);
            for p in pixels {
                o.u32(*p);
            }
        }
        Message::CursorDensity { density } => {
            o.u8(ty::CURSOR_DENSITY);
            o.u8(*density);
        }
        Message::CursorMove {
            output,
            x,
            y,
            visible,
        } => {
            o.u8(ty::CURSOR_MOVE);
            o.u16(*output);
            o.i32(*x);
            o.i32(*y);
            o.bool(*visible);
        }
        Message::CursorLane { key } => {
            o.u8(ty::CURSOR_LANE);
            o.bytes(key);
        }
        Message::Caret {
            output,
            x,
            y,
            width,
            height,
        } => {
            o.u8(ty::CARET);
            o.u16(*output);
            o.i32(*x);
            o.i32(*y);
            o.u16(*width);
            o.u16(*height);
        }
        Message::CursorShape { name } => {
            // A name too long for its length byte is cut there, so the
            // length and the bytes agree; the receiver refuses the name,
            // which is longer than `MAX_CURSOR_NAME` anyway.
            let name = &name.as_bytes()[..name.len().min(usize::from(u8::MAX))];
            o.u8(ty::CURSOR_SHAPE);
            o.u8(name.len() as u8);
            o.bytes(name);
        }
        _ => return false,
    }
    true
}

/// Reads a message of type `kind` after its type byte, if it belongs to
/// this group; `Ok(None)` otherwise.
pub(super) fn decode(kind: u8, i: &mut In<'_>) -> Result<Option<Message>, DecodeError> {
    Ok(Some(match kind {
        ty::CURSOR_IMAGE => {
            let width = i.u16()?;
            let height = i.u16()?;
            if width == 0 || height == 0 || width > MAX_CURSOR || height > MAX_CURSOR {
                return Err(DecodeError::Invalid("cursor size"));
            }
            let hot_x = i.u16()?;
            let hot_y = i.u16()?;
            if hot_x >= width || hot_y >= height {
                return Err(DecodeError::Invalid("cursor hotspot outside image"));
            }
            let count = usize::from(width) * usize::from(height);
            let pixels = i
                .take(count * 4)?
                .chunks_exact(4)
                .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect();
            Message::CursorImage {
                width,
                height,
                hot_x,
                hot_y,
                pixels,
            }
        }
        ty::CURSOR_DENSITY => {
            let density = i.u8()?;
            if !(1..=MAX_CURSOR_DENSITY).contains(&density) {
                return Err(DecodeError::Invalid("cursor density"));
            }
            Message::CursorDensity { density }
        }
        ty::CURSOR_MOVE => Message::CursorMove {
            output: i.u16()?,
            x: i.i32()?,
            y: i.i32()?,
            visible: i.bool()?,
        },
        ty::CURSOR_LANE => Message::CursorLane { key: i.arr()? },
        ty::CARET => Message::Caret {
            output: i.u16()?,
            x: i.i32()?,
            y: i.i32()?,
            width: i.u16()?,
            height: i.u16()?,
        },
        ty::CURSOR_SHAPE => {
            let len = usize::from(i.u8()?);
            let name = i.text(len, "cursor name", crate::valid_cursor_name)?;
            Message::CursorShape { name }
        }
        _ => return Ok(None),
    }))
}
