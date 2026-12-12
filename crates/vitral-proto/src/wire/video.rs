// SPDX-License-Identifier: AGPL-3.0-only
//! Bytes of the video layer messages: create, frame, key frame request,
//! mask and scale.

use super::{ty, DecodeError, In, Out};
use crate::{Chroma, Codec, Message};

/// The bit of the codec byte of `VideoCreate` that marks a 4:4:4 stream.
const YUV444: u8 = 0x80;

/// Writes `msg` if it belongs to this group; returns false otherwise.
pub(super) fn encode(o: &mut Out, msg: &Message) -> bool {
    match msg {
        Message::VideoCreate {
            layer,
            output,
            width,
            height,
            codec,
            chroma,
        } => {
            o.u8(ty::VIDEO_CREATE);
            o.u32(*layer);
            o.u16(*output);
            o.u32(*width);
            o.u32(*height);
            let yuv444 = if *chroma == Chroma::Yuv444 { YUV444 } else { 0 };
            o.u8(*codec as u8 | yuv444);
        }
        Message::VideoFrame {
            layer,
            keyframe,
            data,
        } => {
            o.reserve(data.len() + 10);
            o.u8(ty::VIDEO_FRAME);
            o.u32(*layer);
            o.bool(*keyframe);
            o.data_u32(data);
        }
        Message::VideoKeyframeRequest { layer } => {
            o.u8(ty::VIDEO_KEYFRAME_REQUEST);
            o.u32(*layer);
        }
        Message::VideoMask { layer, tile, bits } => {
            o.u8(ty::VIDEO_MASK);
            o.u32(*layer);
            o.u16(*tile);
            o.data_u32(bits);
        }
        Message::VideoScale {
            layer,
            width,
            height,
        } => {
            o.u8(ty::VIDEO_SCALE);
            o.u32(*layer);
            o.u32(*width);
            o.u32(*height);
        }
        _ => return false,
    }
    true
}

/// Reads a message of type `kind` after its type byte, if it belongs to
/// this group; `Ok(None)` otherwise.
pub(super) fn decode(kind: u8, i: &mut In<'_>) -> Result<Option<Message>, DecodeError> {
    Ok(Some(match kind {
        ty::VIDEO_CREATE => {
            let layer = i.u32()?;
            let output = i.u16()?;
            let (width, height) = even_size(i)?;
            let byte = i.u8()?;
            let codec = Codec::try_from(byte & !YUV444)?;
            let chroma = if byte & YUV444 == 0 {
                Chroma::Yuv420
            } else if codec.cap_444() != 0 {
                Chroma::Yuv444
            } else {
                return Err(DecodeError::Invalid("4:4:4 is only for AV1 and HEVC"));
            };
            Message::VideoCreate {
                layer,
                output,
                width,
                height,
                codec,
                chroma,
            }
        }
        ty::VIDEO_FRAME => {
            let layer = i.u32()?;
            let keyframe = i.bool()?;
            let data = i.data_u32()?;
            if data.is_empty() {
                return Err(DecodeError::Invalid("empty video frame"));
            }
            Message::VideoFrame {
                layer,
                keyframe,
                data,
            }
        }
        ty::VIDEO_KEYFRAME_REQUEST => Message::VideoKeyframeRequest { layer: i.u32()? },
        ty::VIDEO_MASK => {
            let layer = i.u32()?;
            let tile = i.u16()?;
            if tile == 0 {
                return Err(DecodeError::Invalid("video mask tiles of no size"));
            }
            Message::VideoMask {
                layer,
                tile,
                bits: i.data_u32()?,
            }
        }
        ty::VIDEO_SCALE => {
            let layer = i.u32()?;
            let (width, height) = even_size(i)?;
            Message::VideoScale {
                layer,
                width,
                height,
            }
        }
        _ => return Ok(None),
    }))
}

/// Reads the width and height of a video stream: each even, 2 or more, and
/// at most [`crate::MAX_DIMENSION`].
fn even_size(i: &mut In<'_>) -> Result<(u32, u32), DecodeError> {
    let width = i.dimension("video width")?;
    let height = i.dimension("video height")?;
    if width < 2 || height < 2 || width % 2 != 0 || height % 2 != 0 {
        return Err(DecodeError::Invalid("video size must be even, 2 or more"));
    }
    Ok((width, height))
}
