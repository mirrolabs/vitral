// SPDX-License-Identifier: AGPL-3.0-only
//! Bytes of the layer messages: create, destroy, place, update, copy,
//! tiles and blend.

use super::{ty, DecodeError, In, Out};
use crate::{Encoding, Message, MAX_BLEND_ALPHA, TILE, TILE_SLOTS_4K};

/// Writes `msg` if it belongs to this group; returns false otherwise.
pub(super) fn encode(o: &mut Out, msg: &Message) -> bool {
    match msg {
        Message::LayerCreate {
            layer,
            output,
            width,
            height,
        } => {
            o.u8(ty::LAYER_CREATE);
            o.u32(*layer);
            o.u16(*output);
            o.u32(*width);
            o.u32(*height);
        }
        Message::LayerDestroy { layer } => {
            o.u8(ty::LAYER_DESTROY);
            o.u32(*layer);
        }
        Message::LayerPlace {
            layer,
            x,
            y,
            z,
            visible,
        } => {
            o.u8(ty::LAYER_PLACE);
            o.u32(*layer);
            o.i32(*x);
            o.i32(*y);
            o.i16(*z);
            o.bool(*visible);
        }
        Message::LayerUpdate {
            layer,
            rect,
            encoding,
            data,
        } => {
            o.reserve(data.len() + 26);
            o.u8(ty::LAYER_UPDATE);
            o.u32(*layer);
            o.rect(rect);
            o.u8(*encoding as u8);
            o.data_u32(data);
        }
        Message::LayerCopy {
            layer,
            src,
            dst_x,
            dst_y,
        } => {
            o.u8(ty::LAYER_COPY);
            o.u32(*layer);
            o.rect(src);
            o.u32(*dst_x);
            o.u32(*dst_y);
        }
        Message::TileKeep { layer, src, slot } => {
            o.u8(ty::TILE_KEEP);
            o.u32(*layer);
            o.rect(src);
            o.u16(*slot);
        }
        Message::TileDraw {
            slot,
            layer,
            dst_x,
            dst_y,
        } => {
            o.u8(ty::TILE_DRAW);
            o.u16(*slot);
            o.u32(*layer);
            o.u32(*dst_x);
            o.u32(*dst_y);
        }
        Message::LayerBlend {
            layer,
            rect,
            alpha,
            beta,
        } => {
            o.u8(ty::LAYER_BLEND);
            o.u32(*layer);
            o.rect(rect);
            o.u16(*alpha);
            for b in beta {
                o.i16(*b);
            }
        }
        _ => return false,
    }
    true
}

/// Reads a message of type `kind` after its type byte, if it belongs to
/// this group; `Ok(None)` otherwise.
pub(super) fn decode(kind: u8, i: &mut In<'_>) -> Result<Option<Message>, DecodeError> {
    Ok(Some(match kind {
        ty::LAYER_CREATE => Message::LayerCreate {
            layer: i.u32()?,
            output: i.u16()?,
            width: i.dimension("layer width")?,
            height: i.dimension("layer height")?,
        },
        ty::LAYER_DESTROY => Message::LayerDestroy { layer: i.u32()? },
        ty::LAYER_PLACE => Message::LayerPlace {
            layer: i.u32()?,
            x: i.i32()?,
            y: i.i32()?,
            z: i.i16()?,
            visible: i.bool()?,
        },
        ty::LAYER_UPDATE => {
            let layer = i.u32()?;
            let rect = i.rect()?;
            let encoding = Encoding::try_from(i.u8()?)?;
            let data = i.data_u32()?;
            if encoding == Encoding::Raw && rect.area() * 4 != data.len() as u64 {
                return Err(DecodeError::Invalid("raw data does not match rectangle"));
            }
            Message::LayerUpdate {
                layer,
                rect,
                encoding,
                data,
            }
        }
        ty::LAYER_COPY => Message::LayerCopy {
            layer: i.u32()?,
            src: i.rect()?,
            dst_x: i.u32()?,
            dst_y: i.u32()?,
        },
        ty::TILE_KEEP => {
            let layer = i.u32()?;
            // `rect` already refused an empty rectangle.
            let src = i.rect()?;
            if src.w > TILE || src.h > TILE {
                return Err(DecodeError::Invalid("tile size"));
            }
            let slot = i.u16()?;
            if slot >= TILE_SLOTS_4K {
                return Err(DecodeError::Invalid("tile slot"));
            }
            Message::TileKeep { layer, src, slot }
        }
        ty::TILE_DRAW => {
            let slot = i.u16()?;
            if slot >= TILE_SLOTS_4K {
                return Err(DecodeError::Invalid("tile slot"));
            }
            Message::TileDraw {
                slot,
                layer: i.u32()?,
                dst_x: i.u32()?,
                dst_y: i.u32()?,
            }
        }
        ty::LAYER_BLEND => {
            let layer = i.u32()?;
            let rect = i.rect()?;
            let alpha = i.u16()?;
            if alpha > MAX_BLEND_ALPHA {
                return Err(DecodeError::Invalid("blend alpha"));
            }
            let mut beta = [0i16; 3];
            for b in &mut beta {
                *b = i.i16()?;
                if !(-255..=255).contains(b) {
                    return Err(DecodeError::Invalid("blend beta"));
                }
            }
            Message::LayerBlend {
                layer,
                rect,
                alpha,
                beta,
            }
        }
        _ => return Ok(None),
    }))
}
