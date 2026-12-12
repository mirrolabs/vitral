// SPDX-License-Identifier: AGPL-3.0-only
//! Bytes of the session messages: greeting, features, goodbye,
//! certificates, the receiver's screens and the sender's outputs.

use super::{ty, DecodeError, In, Out};
use crate::{Message, Role, Screen, MAGIC, MAX_CERTIFICATES, MAX_SCREENS};

/// The highest refresh rate a [`Message::DisplayRate`] may announce, in
/// hertz.
const MAX_DISPLAY_RATE: u16 = 1000;

/// Writes `msg` if it belongs to this group; returns false otherwise.
pub(super) fn encode(o: &mut Out, msg: &Message) -> bool {
    match msg {
        Message::Hello {
            version,
            role,
            caps,
        } => {
            o.u8(ty::HELLO);
            o.bytes(&MAGIC);
            o.u16(*version);
            o.u8(*role as u8);
            o.u32(*caps);
        }
        Message::Features { caps } => {
            o.u8(ty::FEATURES);
            o.u32(*caps);
        }
        Message::Goodbye { reason } => {
            o.u8(ty::GOODBYE);
            o.u8(*reason);
        }
        Message::Certificates { hashes } => {
            o.u8(ty::CERTIFICATES);
            o.u8(hashes.len().min(usize::from(u8::MAX)) as u8);
            for hash in hashes {
                o.bytes(hash);
            }
        }
        Message::ScreenSize { width, height } => {
            o.u8(ty::SCREEN_SIZE);
            o.u32(*width);
            o.u32(*height);
        }
        Message::DisplayRate { hz } => {
            o.u8(ty::DISPLAY_RATE);
            o.u16(*hz);
        }
        Message::Screens { screens } => {
            o.u8(ty::SCREENS);
            o.u8(screens.len().min(usize::from(u8::MAX)) as u8);
            for s in screens {
                o.u16(s.id);
                o.u32(s.width);
                o.u32(s.height);
                o.u16(s.scale);
                o.i32(s.x);
                o.i32(s.y);
            }
        }
        Message::OutputConfig {
            output,
            width,
            height,
            refresh_mhz,
        } => {
            o.u8(ty::OUTPUT_CONFIG);
            o.u16(*output);
            o.u32(*width);
            o.u32(*height);
            o.u32(*refresh_mhz);
        }
        _ => return false,
    }
    true
}

/// Reads a message of type `kind` after its type byte, if it belongs to
/// this group; `Ok(None)` otherwise.
pub(super) fn decode(kind: u8, i: &mut In<'_>) -> Result<Option<Message>, DecodeError> {
    Ok(Some(match kind {
        ty::HELLO => {
            if i.arr::<4>()? != MAGIC {
                return Err(DecodeError::Invalid("bad magic"));
            }
            let version = i.u16()?;
            let role = Role::try_from(i.u8()?)?;
            Message::Hello {
                version,
                role,
                caps: i.u32()?,
            }
        }
        ty::FEATURES => Message::Features { caps: i.u32()? },
        ty::GOODBYE => Message::Goodbye { reason: i.u8()? },
        ty::CERTIFICATES => {
            let count = usize::from(i.u8()?);
            if !(1..=MAX_CERTIFICATES).contains(&count) {
                return Err(DecodeError::Invalid("certificate count"));
            }
            let hashes = (0..count)
                .map(|_| i.arr::<32>())
                .collect::<Result<_, _>>()?;
            Message::Certificates { hashes }
        }
        ty::SCREEN_SIZE => Message::ScreenSize {
            width: i.dimension("screen width")?,
            height: i.dimension("screen height")?,
        },
        ty::DISPLAY_RATE => {
            let hz = i.u16()?;
            if !(1..=MAX_DISPLAY_RATE).contains(&hz) {
                return Err(DecodeError::Invalid("display rate"));
            }
            Message::DisplayRate { hz }
        }
        ty::SCREENS => {
            let count = usize::from(i.u8()?);
            if !(1..=MAX_SCREENS).contains(&count) {
                return Err(DecodeError::Invalid("screen count"));
            }
            let screens = (0..count)
                .map(|_| {
                    Ok(Screen {
                        id: i.u16()?,
                        width: i.dimension("screen width")?,
                        height: i.dimension("screen height")?,
                        scale: i.u16()?,
                        x: i.i32()?,
                        y: i.i32()?,
                    })
                })
                .collect::<Result<Vec<_>, DecodeError>>()?;
            if !crate::valid_screens(&screens) {
                return Err(DecodeError::Invalid("screen scale or identifier"));
            }
            Message::Screens { screens }
        }
        ty::OUTPUT_CONFIG => Message::OutputConfig {
            output: i.u16()?,
            width: i.dimension("output width")?,
            height: i.dimension("output height")?,
            refresh_mhz: i.u32()?,
        },
        _ => return Ok(None),
    }))
}
