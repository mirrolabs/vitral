// SPDX-License-Identifier: AGPL-3.0-only
//! How the pixels of a layer update travel, and the features each encoding
//! needs.

use crate::{caps, DecodeError};

/// How the pixel bytes of a [`crate::Message::LayerUpdate`] are packed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// Uncompressed XRGB8888, little-endian, row-major.
    Raw = 0,
    /// XRGB8888 compressed as one LZ4 block, prefixed with its uncompressed
    /// size.
    Lz4 = 1,
    /// Each byte replaced by its difference from the same byte of the pixel
    /// to its left (the first pixel of a row unchanged), then compressed as
    /// one LZ4 block.
    Lz4Sub = 2,
    /// XRGB8888 compressed as one Zstandard frame, prefixed with its
    /// uncompressed size.
    Zstd = 3,
    /// Compact lossless packing (spec §5.6.1): a solid fill, a 1, 2 or
    /// 4-bit palette, or 24-bit planes (green, then red and blue minus
    /// green, each as horizontal differences) compressed with LZ4 or
    /// Zstandard.
    Packed = 4,
    /// The difference, byte by byte and modulo 256, between the new pixels
    /// and those the layer holds in the rectangle, stored in one of the
    /// other encodings after a byte naming it (spec §5.6.2). Unchanged
    /// pixels become zeros.
    Delta = 5,
}

impl Encoding {
    /// The capability bit both peers must announce before this encoding
    /// may travel; 0 for [`Encoding::Raw`], which every peer takes.
    ///
    /// Some forms of [`Encoding::Packed`] need further bits, which depend
    /// on the data (`vitral_codec::packed_needs`). [`Encoding::Delta`]
    /// needs a bit of the second word ([`Encoding::cap_more`]) and those of
    /// the encoding of its differences (`vitral_codec::delta_needs`).
    pub const fn cap(self) -> u32 {
        match self {
            Encoding::Raw | Encoding::Delta => 0,
            Encoding::Lz4 => caps::LZ4,
            Encoding::Lz4Sub => caps::LZ4_SUB,
            Encoding::Zstd => caps::ZSTD,
            Encoding::Packed => caps::PACKED,
        }
    }

    /// The capability bit of the second word ([`caps::more`]) both peers
    /// must announce before this encoding may travel; 0 for every encoding
    /// but [`Encoding::Delta`].
    pub const fn cap_more(self) -> u32 {
        match self {
            Encoding::Delta => caps::more::DELTA,
            _ => 0,
        }
    }
}

impl TryFrom<u8> for Encoding {
    type Error = DecodeError;

    /// Reads the `encoding` byte of [`crate::Message::LayerUpdate`].
    fn try_from(byte: u8) -> Result<Self, DecodeError> {
        match byte {
            0 => Ok(Encoding::Raw),
            1 => Ok(Encoding::Lz4),
            2 => Ok(Encoding::Lz4Sub),
            3 => Ok(Encoding::Zstd),
            4 => Ok(Encoding::Packed),
            5 => Ok(Encoding::Delta),
            _ => Err(DecodeError::Invalid("unknown encoding")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{decode, encode, Message, Rect};

    #[test]
    fn a_delta_update_round_trips_and_needs_the_second_word() {
        let msg = Message::LayerUpdate {
            layer: 7,
            rect: Rect::new(0, 0, 100, 100),
            encoding: Encoding::Delta,
            data: vec![4, 0, 0, 0, 0, 0],
        };
        let bytes = encode(&msg);
        // Type, layer, rectangle, then the encoding byte.
        assert_eq!(bytes[1 + 4 + 16], 5);
        assert_eq!(decode(&bytes), Ok(msg));
        let mut unknown = bytes.clone();
        unknown[1 + 4 + 16] = 6;
        assert!(decode(&unknown).is_err());
        assert_eq!(Encoding::Delta.cap(), 0);
        assert_eq!(Encoding::Delta.cap_more(), caps::more::DELTA);
        assert_eq!(Encoding::Packed.cap_more(), 0);
        assert_ne!(caps::more::ALL & caps::more::DELTA, 0);
        assert!(caps::more::names(caps::more::DELTA) == ["delta"]);
    }
}
