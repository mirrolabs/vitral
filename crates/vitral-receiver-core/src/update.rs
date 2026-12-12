// SPDX-License-Identifier: AGPL-3.0-only
//! Applying `LayerUpdate`: the encoding's features, then the pixels of the
//! rectangle written into the layer's cache, or added to it for a delta.

use vitral_proto::{Encoding, Rect};

use crate::draw::blit;
use crate::{require, Applied, Receiver, ReceiverError};

impl Receiver {
    /// Writes new pixels into `rect` of a layer, once `encoding` and the
    /// form of `data` are among the `negotiated` features.
    ///
    /// An [`Encoding::Delta`] update adds its differences to the pixels the
    /// layer holds in `rect` (spec §5.6.2). Every check comes before
    /// decoding: the features, the layer, and `rect` inside it.
    pub(crate) fn update_layer(
        &mut self,
        layer: u32,
        rect: Rect,
        encoding: Encoding,
        data: &[u8],
        negotiated: u32,
    ) -> Applied {
        let needed = match encoding {
            Encoding::Packed => encoding.cap() | vitral_codec::packed_needs(data),
            Encoding::Delta => vitral_codec::delta_needs(data),
            _ => encoding.cap(),
        };
        let name = encoding_name(encoding);
        require(negotiated, needed, name)?;
        require(self.negotiated_more(), encoding.cap_more(), name)?;
        let l = self
            .layers
            .get_mut(&layer)
            .ok_or(ReceiverError::UnknownLayer(layer))?;
        if l.video.is_some() {
            return Err(ReceiverError::IsVideoLayer(layer));
        }
        if rect.is_empty() || !rect.fits_in(l.width, l.height) {
            return Err(ReceiverError::OutOfBounds);
        }
        let values = vitral_codec::decode(encoding, data, rect.area() as usize, rect.w)?;
        if encoding == Encoding::Delta {
            add_into(&mut l.pixels, l.width, &values, rect);
        } else {
            blit(&mut l.pixels, l.width, &values, rect);
        }
        if l.visible {
            // A layer may be placed anywhere; saturate so positions never
            // overflow.
            let x = l.x.saturating_add(rect.x as i32);
            let (out, y) = (l.output, l.y.saturating_add(rect.y as i32));
            self.damage(out, x, y, rect.w, rect.h);
        }
        Ok(None)
    }
}

/// Adds `differences` (`rect.w` by `rect.h`, row-major) to the pixels of
/// `dst`, a surface `stride` pixels wide, inside `rect`.
///
/// The caller has checked that `rect` is not empty and lies inside `dst`.
fn add_into(dst: &mut [u32], stride: u32, differences: &[u32], rect: Rect) {
    let (stride, w) = (stride as usize, rect.w as usize);
    for (row, chunk) in differences.chunks_exact(w).enumerate() {
        let start = (rect.y as usize + row) * stride + rect.x as usize;
        vitral_codec::add_differences(&mut dst[start..start + w], chunk);
    }
}

/// The name of `encoding`'s capability, for [`ReceiverError::NotNegotiated`].
fn encoding_name(encoding: Encoding) -> &'static str {
    match encoding {
        Encoding::Raw => "raw",
        Encoding::Lz4 => "lz4",
        Encoding::Lz4Sub => "lz4-sub",
        Encoding::Zstd => "zstd",
        Encoding::Packed => "packed",
        Encoding::Delta => "delta",
    }
}
