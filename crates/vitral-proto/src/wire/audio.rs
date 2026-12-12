// SPDX-License-Identifier: AGPL-3.0-only
//! Bytes of the audio messages: stream start, packets, the receiver's
//! sound button, and where the sound plays (spec §5.18).

use super::{ty, DecodeError, In, Out};
use crate::{
    audio_owner, AudioCodec, Message, AUDIO_FRAMES_US, AUDIO_PACKET_HEADER, MAX_AUDIO_NAME,
    MAX_AUDIO_PACKET,
};

/// Writes `msg` if it belongs to this group; returns false otherwise.
pub(super) fn encode(o: &mut Out, msg: &Message) -> bool {
    match msg {
        Message::AudioStart {
            codec,
            channels,
            frame_us,
            key,
        } => {
            o.u8(ty::AUDIO_START);
            o.u8(*codec as u8);
            o.u8(*channels);
            o.u32(*frame_us);
            if let Some(key) = key {
                o.bytes(key);
            }
        }
        Message::AudioPacket {
            seq,
            captured_us,
            data,
        } => {
            o.reserve(data.len() + AUDIO_PACKET_HEADER);
            o.u8(ty::AUDIO_PACKET);
            o.u32(*seq);
            o.u64(*captured_us);
            // Data longer than a `u16` gets the length `u16::MAX`, above
            // `MAX_AUDIO_PACKET`, so the receiver refuses the packet.
            o.u16(u16::try_from(data.len()).unwrap_or(u16::MAX));
            o.bytes(data);
        }
        Message::AudioWant { play } => {
            o.u8(ty::AUDIO_WANT);
            o.bool(*play);
        }
        Message::AudioOwner { state, name } => {
            o.u8(ty::AUDIO_OWNER);
            o.u8(*state);
            o.text_u8(name, MAX_AUDIO_NAME);
        }
        _ => return false,
    }
    true
}

/// Reads a message of type `kind` after its type byte, if it belongs to
/// this group; `Ok(None)` otherwise.
pub(super) fn decode(kind: u8, i: &mut In<'_>) -> Result<Option<Message>, DecodeError> {
    Ok(Some(match kind {
        ty::AUDIO_START => {
            let codec = AudioCodec::try_from(i.u8()?)?;
            let channels = i.u8()?;
            if !(1..=2).contains(&channels) {
                return Err(DecodeError::Invalid("audio channels"));
            }
            let frame_us = i.u32()?;
            if !AUDIO_FRAMES_US.contains(&frame_us) {
                return Err(DecodeError::Invalid("audio frame duration"));
            }
            // The audio lane's key is present only when the packets travel
            // on that lane; the frame's length tells.
            let key = match i.remaining() {
                0 => None,
                _ => Some(i.arr::<32>()?),
            };
            Message::AudioStart {
                codec,
                channels,
                frame_us,
                key,
            }
        }
        ty::AUDIO_PACKET => {
            let seq = i.u32()?;
            let captured_us = i.u64()?;
            let len = usize::from(i.u16()?);
            if !(1..=MAX_AUDIO_PACKET).contains(&len) {
                return Err(DecodeError::Invalid("audio packet length"));
            }
            Message::AudioPacket {
                seq,
                captured_us,
                data: i.take(len)?.to_vec(),
            }
        }
        ty::AUDIO_WANT => Message::AudioWant { play: i.bool()? },
        ty::AUDIO_OWNER => {
            let state = i.u8()?;
            if state > audio_owner::LAST {
                return Err(DecodeError::Invalid("unknown audio owner state"));
            }
            let len = usize::from(i.u8()?);
            let name = i.text(len, "audio owner name", crate::valid_audio_name)?;
            Message::AudioOwner { state, name }
        }
        _ => return Ok(None),
    }))
}
