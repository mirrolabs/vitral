// SPDX-License-Identifier: AGPL-3.0-only
//! Byte-level encoding and decoding of messages, and their framing. All
//! integers are little-endian.
//!
//! Each group of messages has its own module, which writes and reads both
//! directions. The decoder treats its input as untrusted: every length is
//! checked, unknown values are rejected and trailing bytes are an error.

use std::fmt;
use std::io::{self, Read, Write};

use crate::Message;

mod audio;
mod bytes;
mod cursor;
mod frame;
mod input;
mod layer;
mod session;
mod video;
mod windows;

use bytes::{In, Out};

/// The largest payload [`read_frame`] and [`write_frame`] accept. Senders
/// split larger updates.
pub const MAX_FRAME_LEN: usize = 32 * 1024 * 1024;

/// The message type bytes, the first byte of every payload (spec §5).
mod ty {
    pub const HELLO: u8 = 0x01;
    pub const OUTPUT_CONFIG: u8 = 0x02;
    pub const GOODBYE: u8 = 0x03;
    pub const SCREEN_SIZE: u8 = 0x04;
    pub const CERTIFICATES: u8 = 0x05;
    pub const SCREENS: u8 = 0x06;
    pub const DISPLAY_RATE: u8 = 0x07;
    pub const FEATURES: u8 = 0x08;
    pub const LAYER_CREATE: u8 = 0x10;
    pub const LAYER_DESTROY: u8 = 0x11;
    pub const LAYER_PLACE: u8 = 0x12;
    pub const LAYER_UPDATE: u8 = 0x13;
    pub const LAYER_COPY: u8 = 0x14;
    pub const TILE_KEEP: u8 = 0x15;
    pub const TILE_DRAW: u8 = 0x16;
    pub const LAYER_BLEND: u8 = 0x17;
    pub const CURSOR_IMAGE: u8 = 0x20;
    pub const CURSOR_MOVE: u8 = 0x21;
    pub const CURSOR_SHAPE: u8 = 0x22;
    pub const CARET: u8 = 0x23;
    pub const CURSOR_DENSITY: u8 = 0x24;
    pub const CURSOR_LANE: u8 = 0x25;
    pub const COMMIT: u8 = 0x30;
    pub const ACK: u8 = 0x31;
    pub const VIDEO_CREATE: u8 = 0x40;
    pub const VIDEO_FRAME: u8 = 0x41;
    pub const VIDEO_KEYFRAME_REQUEST: u8 = 0x42;
    pub const VIDEO_MASK: u8 = 0x43;
    pub const VIDEO_SCALE: u8 = 0x44;
    pub const POINTER_MOTION: u8 = 0x50;
    pub const POINTER_BUTTON: u8 = 0x51;
    pub const POINTER_AXIS: u8 = 0x52;
    pub const KEY: u8 = 0x53;
    pub const TOUCH: u8 = 0x54;
    pub const TEXT: u8 = 0x55;
    pub const REPORT: u8 = 0x56;
    pub const CHECK: u8 = 0x57;
    pub const FINGER_SCROLL: u8 = 0x58;
    pub const PEN: u8 = 0x5f;
    pub const AUDIO_START: u8 = 0x60;
    pub const AUDIO_PACKET: u8 = 0x61;
    pub const AUDIO_WANT: u8 = 0x62;
    pub const AUDIO_OWNER: u8 = 0x63;
    pub const WINDOW_LIST: u8 = 0x70;
    pub const WINDOW_REQUEST: u8 = 0x71;
    pub const TEXT_FOCUS: u8 = 0x72;
    pub const SCREEN_OPTIONS: u8 = 0x73;
    pub const SCREEN_REQUEST: u8 = 0x74;
}

/// Why a payload could not be decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DecodeError {
    /// The payload ended before the message did.
    Truncated,
    /// This many bytes were left after the message.
    TrailingBytes(usize),
    /// The first byte is not a known message type.
    UnknownType(u8),
    /// A field holds a value this version does not allow; the text names
    /// the field.
    Invalid(&'static str),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::Truncated => write!(f, "message is truncated"),
            DecodeError::TrailingBytes(n) => write!(f, "{n} unexpected bytes after message"),
            DecodeError::UnknownType(t) => write!(f, "unknown message type 0x{t:02x}"),
            DecodeError::Invalid(what) => write!(f, "invalid field: {what}"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// Encodes one message into a payload, without the length prefix.
///
/// Encoding never fails. A message with values the protocol does not allow
/// still encodes, and the receiver rejects it; [`write_frame`] refuses a
/// payload above [`MAX_FRAME_LEN`]. Text fields and the window list are cut
/// to their limits, so each length field matches the bytes that follow.
#[must_use]
pub fn encode(msg: &Message) -> Vec<u8> {
    let mut o = Out::with_capacity(32);
    let written = session::encode(&mut o, msg)
        || layer::encode(&mut o, msg)
        || cursor::encode(&mut o, msg)
        || frame::encode(&mut o, msg)
        || video::encode(&mut o, msg)
        || input::encode(&mut o, msg)
        || audio::encode(&mut o, msg)
        || windows::encode(&mut o, msg);
    debug_assert!(written, "no encoder for {}", msg.kind());
    o.into_bytes()
}

/// Decodes one payload, without the length prefix.
///
/// Fails on an unknown type, a field this version does not allow, a payload
/// that ends early, or bytes left after the message.
pub fn decode(payload: &[u8]) -> Result<Message, DecodeError> {
    type Group = fn(u8, &mut In<'_>) -> Result<Option<Message>, DecodeError>;
    const GROUPS: [Group; 8] = [
        session::decode,
        layer::decode,
        cursor::decode,
        frame::decode,
        video::decode,
        input::decode,
        audio::decode,
        windows::decode,
    ];
    let mut i = In::new(payload);
    let kind = i.u8()?;
    let mut msg = None;
    for group in GROUPS {
        msg = group(kind, &mut i)?;
        if msg.is_some() {
            break;
        }
    }
    let msg = msg.ok_or(DecodeError::UnknownType(kind))?;
    if i.remaining() != 0 {
        return Err(DecodeError::TrailingBytes(i.remaining()));
    }
    Ok(msg)
}

/// Writes one frame: the payload's length as a `u32`, then the payload.
///
/// Fails with [`io::ErrorKind::InvalidInput`] if the payload is empty or
/// longer than [`MAX_FRAME_LEN`], as [`read_frame`] would refuse it.
pub fn write_frame<W: Write + ?Sized>(w: &mut W, payload: &[u8]) -> io::Result<()> {
    if payload.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty frame"));
    }
    if payload.len() > MAX_FRAME_LEN {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "frame too large",
        ));
    }
    w.write_all(&(payload.len() as u32).to_le_bytes())?;
    w.write_all(payload)
}

/// Reads one frame and returns its payload, or `Ok(None)` when the stream
/// ends cleanly, before the first byte of a frame.
///
/// Fails with [`io::ErrorKind::InvalidData`] on a length of 0 or above
/// [`MAX_FRAME_LEN`], and with [`io::ErrorKind::UnexpectedEof`] if the
/// stream ends inside a frame, its length included.
pub fn read_frame<R: Read + ?Sized>(r: &mut R) -> io::Result<Option<Vec<u8>>> {
    let mut len = [0u8; 4];
    loop {
        match r.read(&mut len[..1]) {
            Ok(0) => return Ok(None),
            Ok(_) => break,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(e),
        }
    }
    r.read_exact(&mut len[1..])?;
    let len = u32::from_le_bytes(len) as usize;
    if len == 0 || len > MAX_FRAME_LEN {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "bad frame length",
        ));
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)?;
    Ok(Some(buf))
}

#[cfg(test)]
mod tests;
