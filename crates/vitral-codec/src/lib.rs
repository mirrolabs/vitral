// SPDX-License-Identifier: AGPL-3.0-only
//! Pixel encodings of [`vitral_proto::Message::LayerUpdate`], and pixel
//! helpers shared by senders and receivers.
//!
//! Pixels are XRGB8888 values held in `u32`, row-major. On the wire they
//! are little-endian bytes, raw or compressed losslessly as a whole
//! rectangle ([`Encoding`]). [`encode`] picks the smallest encoding a
//! [`Policy`] allows; [`decode`] reverses any of them and never allocates
//! more than the rectangle needs. Video layers use separate codecs.

use std::fmt;

mod delta;
mod filter;
mod packed;
mod ppm;
pub mod zstd;

pub use delta::{add_differences, differences, encode_over, needs as delta_needs};
pub use ppm::write_ppm;
pub use vitral_proto::Encoding;

/// Why pixel data could not be decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum CodecError {
    /// The data does not decode to exactly the expected number of bytes.
    SizeMismatch { expected: usize, found: usize },
    /// The compressed data is corrupt or malformed.
    Corrupt,
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CodecError::SizeMismatch { expected, found } => {
                write!(f, "expected {expected} bytes of pixels, found {found}")
            }
            CodecError::Corrupt => write!(f, "corrupt compressed data"),
        }
    }
}

impl std::error::Error for CodecError {}

/// The encodings [`encode`] may choose from. Each policy keeps an encoding
/// only when it is smaller than the raw pixels.
///
/// A sender picks the policy from the features both peers negotiated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    /// Raw pixels only: the least CPU time, the most bytes.
    RawOnly,
    /// LZ4 ([`Encoding::Lz4`]).
    PreferLz4,
    /// LZ4 with or without the horizontal difference filter
    /// ([`Encoding::Lz4Sub`]), whichever is smaller.
    PreferFiltered,
    /// As [`Policy::PreferFiltered`], plus Zstandard ([`Encoding::Zstd`])
    /// for large updates: for links where bytes cost more than the
    /// receiver's decoding time.
    Compact,
    /// As [`Policy::PreferFiltered`], plus [`Encoding::Packed`]: solid
    /// fills, 1, 2 or 4-bit palettes, and 24-bit planes compressed with
    /// LZ4.
    PreferPacked,
    /// As [`Policy::Compact`], plus [`Encoding::Packed`] with planes
    /// compressed with Zstandard for large updates without a palette.
    CompactPacked,
    /// As [`Policy::CompactPacked`], plus the built-in Zstandard dictionary
    /// for small and medium updates without a palette, when it is smaller.
    CompactPackedDict,
}

/// Converts pixels to their little-endian bytes.
#[must_use]
pub fn pixels_to_bytes(pixels: &[u32]) -> Vec<u8> {
    if cfg!(target_endian = "little") {
        // The pixels in memory are already their little-endian bytes: one copy.
        return bytemuck::cast_slice(pixels).to_vec();
    }
    let mut out = Vec::with_capacity(pixels.len() * 4);
    for p in pixels {
        out.extend_from_slice(&p.to_le_bytes());
    }
    out
}

/// Encodes one row-major rectangle of `width` pixels per row, and returns
/// the encoding chosen with its bytes.
///
/// When `width` does not divide `pixels.len()`, the buffer is treated as
/// one row.
#[must_use]
pub fn encode(pixels: &[u32], width: u32, policy: Policy) -> (Encoding, Vec<u8>) {
    match policy {
        Policy::RawOnly => (Encoding::Raw, pixels_to_bytes(pixels)),
        Policy::PreferLz4 => lz4_or_raw(pixels_to_bytes(pixels)),
        Policy::PreferFiltered => filtered_or_not(pixels, width),
        Policy::Compact => compact(pixels, width),
        Policy::PreferPacked => packed_fast(pixels, width),
        Policy::CompactPacked => packed_compact(pixels, width, false),
        Policy::CompactPackedDict => packed_compact(pixels, width, true),
    }
}

/// The capability bits an [`Encoding::Packed`] update needs besides
/// `caps::PACKED`, by its form (spec §5.6.1): `caps::ZSTD` for a
/// Zstandard form, plus `caps::ZSTD_DICT` for the form with the dictionary.
#[must_use]
pub fn packed_needs(data: &[u8]) -> u32 {
    packed::needs(data)
}

/// The three planes [`Encoding::Packed`] compresses for a picture with many
/// colours, as the built-in Zstandard dictionary sees them: green, red
/// minus green and blue minus green, each as differences along its row.
///
/// Returns `None` when the pixels' top bytes differ. Used to train the
/// dictionary.
#[must_use]
pub fn planar_planes(pixels: &[u32], width: u32) -> Option<Vec<u8>> {
    packed::planes(pixels, width)
}

/// Updates of up to this many pixels are compressed both ways, with and
/// without the filter, and the smaller kept; larger ones choose from a
/// sample of their rows, so as not to compress them twice.
const BOTH_WAYS_UP_TO: usize = 65_536;
/// Rows of a large update compressed both ways to choose.
const SAMPLE_ROWS: u32 = 8;

/// LZ4 with or without the filter, whichever is smaller: the filter
/// shrinks gradients and photographs, and enlarges text, tables and flat
/// colours; raw when neither is smaller.
fn filtered_or_not(pixels: &[u32], width: u32) -> (Encoding, Vec<u8>) {
    let width = width.max(1);
    let (encoding, compressed) = if pixels.len() <= BOTH_WAYS_UP_TO {
        let plain = lz4_flex::block::compress_prepend_size(&pixels_to_bytes(pixels));
        let sub = lz4_flex::block::compress_prepend_size(&filter::sub(pixels, width));
        if sub.len() < plain.len() {
            (Encoding::Lz4Sub, sub)
        } else {
            (Encoding::Lz4, plain)
        }
    } else if sample_prefers_filter(pixels, width) {
        let sub = lz4_flex::block::compress_prepend_size(&filter::sub(pixels, width));
        (Encoding::Lz4Sub, sub)
    } else {
        let plain = lz4_flex::block::compress_prepend_size(&pixels_to_bytes(pixels));
        (Encoding::Lz4, plain)
    };
    if compressed.len() < pixels.len() * 4 {
        (encoding, compressed)
    } else {
        (Encoding::Raw, pixels_to_bytes(pixels))
    }
}

/// Updates of at least this many pixels go as Zstandard under
/// [`Policy::Compact`]: below it the bytes saved are few.
#[cfg(feature = "zstd-encode")]
const ZSTD_FROM: usize = 16_384;

/// Zstandard for a large update, where it is built in; LZ4 otherwise.
fn compact(pixels: &[u32], width: u32) -> (Encoding, Vec<u8>) {
    #[cfg(feature = "zstd-encode")]
    if pixels.len() >= ZSTD_FROM {
        if let Some(z) = zstd::encode(&pixels_to_bytes(pixels)) {
            if z.len() < pixels.len() * 4 {
                return (Encoding::Zstd, z);
            }
        }
    }
    filtered_or_not(pixels, width)
}

/// Fast path with [`Encoding::Packed`]: solid fills and <=16-colour UI palettes
/// return immediately; richer rectangles pick the smallest of plain LZ4,
/// `Lz4Sub`, and 24-bit planar green-subtract LZ4 (sampled for large areas).
fn packed_fast(pixels: &[u32], width: u32) -> (Encoding, Vec<u8>) {
    let raw_len = pixels.len() * 4;
    if let Some(p) = packed::try_palette(pixels) {
        if p.len() < raw_len {
            return (Encoding::Packed, p);
        }
    }
    let width = width.max(1);
    if pixels.len() <= BOTH_WAYS_UP_TO {
        let (enc, best) = filtered_or_not(pixels, width);
        if let Some(planar) = packed::encode_planar(pixels, width, false, false) {
            if planar.len() < best.len() {
                return (Encoding::Packed, planar);
            }
        }
        return (enc, best);
    }
    let (plain, sub) = sample_lz4_sizes(pixels, width);
    let planar = packed::sample_planar_lz4(pixels, width, SAMPLE_ROWS).unwrap_or(usize::MAX);
    if planar < plain.min(sub) {
        if let Some(data) = packed::encode_planar(pixels, width, false, false) {
            if data.len() < raw_len {
                return (Encoding::Packed, data);
            }
        }
    }
    filtered_or_not(pixels, width)
}

/// Compact path with [`Encoding::Packed`]: solid/palette first, then 24-bit
/// planar green-subtract + Zstandard (with UI dictionary if `use_dict`),
/// falling back to [`compact`] if pixels have mixed top bytes or do not shrink.
fn packed_compact(pixels: &[u32], width: u32, use_dict: bool) -> (Encoding, Vec<u8>) {
    let raw_len = pixels.len() * 4;
    if let Some(p) = packed::try_palette(pixels) {
        if p.len() < raw_len {
            return (Encoding::Packed, p);
        }
    }
    if let Some(planar) = packed::encode_planar(pixels, width.max(1), true, use_dict) {
        if planar.len() < raw_len {
            return (Encoding::Packed, planar);
        }
    }
    compact(pixels, width)
}

/// Compressed sample sizes of plain LZ4 vs horizontal-sub LZ4 on `SAMPLE_ROWS`.
fn sample_lz4_sizes(pixels: &[u32], width: u32) -> (usize, usize) {
    let rows = pixels.len() / width as usize;
    let step = (rows / SAMPLE_ROWS as usize).max(1);
    let (mut plain, mut sub) = (0, 0);
    for y in (0..rows).step_by(step) {
        let row = &pixels[y * width as usize..(y + 1) * width as usize];
        plain += lz4_flex::block::compress(&pixels_to_bytes(row)).len();
        sub += lz4_flex::block::compress(&filter::sub(row, width)).len();
    }
    (plain, sub)
}

/// True if the filter shrinks [`SAMPLE_ROWS`] rows spread over `pixels`
/// more than plain LZ4 does.
fn sample_prefers_filter(pixels: &[u32], width: u32) -> bool {
    let (plain, sub) = sample_lz4_sizes(pixels, width);
    sub < plain
}

/// LZ4 when it is smaller than the raw bytes, raw otherwise.
fn lz4_or_raw(raw: Vec<u8>) -> (Encoding, Vec<u8>) {
    let compressed = lz4_flex::block::compress_prepend_size(&raw);
    if compressed.len() < raw.len() {
        (Encoding::Lz4, compressed)
    } else {
        (Encoding::Raw, raw)
    }
}

/// Decodes `data` in `encoding` into exactly `expected_pixels` pixels, rows
/// of `width` pixels.
///
/// For [`Encoding::Delta`] the values are differences, which the receiver
/// adds to the pixels it holds ([`add_differences`]). Never allocates more
/// than `expected_pixels`, whatever the data claims. Fails if the data is
/// corrupt or does not hold exactly that many pixels.
pub fn decode(
    encoding: Encoding,
    data: &[u8],
    expected_pixels: usize,
    width: u32,
) -> Result<Vec<u32>, CodecError> {
    match encoding {
        Encoding::Packed => return packed::decode(data, expected_pixels, width),
        Encoding::Delta => return delta::decode(data, expected_pixels, width),
        _ => {}
    }
    let expected = expected_pixels.checked_mul(4).ok_or(CodecError::Corrupt)?;
    if encoding == Encoding::Raw && data.len() != expected {
        return Err(CodecError::SizeMismatch {
            expected,
            found: data.len(),
        });
    }
    if matches!(encoding, Encoding::Lz4 | Encoding::Lz4Sub) {
        let size = data.get(..4).ok_or(CodecError::Corrupt)?;
        let claimed = u32::from_le_bytes([size[0], size[1], size[2], size[3]]) as usize;
        if claimed != expected {
            return Err(CodecError::SizeMismatch {
                expected,
                found: claimed,
            });
        }
    }
    // Decode in place into the pixels seen as bytes: decoding into a byte
    // buffer and converting it pixel by pixel costs as much again as the
    // decoding itself.
    let mut pixels = vec![0u32; expected_pixels];
    let bytes: &mut [u8] = bytemuck::cast_slice_mut(&mut pixels);
    match encoding {
        Encoding::Raw => bytes.copy_from_slice(data),
        Encoding::Zstd => zstd::decode(data, bytes)?,
        Encoding::Lz4 | Encoding::Lz4Sub => {
            let n = lz4_flex::block::decompress_into(&data[4..], bytes)
                .map_err(|_| CodecError::Corrupt)?;
            if n != expected {
                return Err(CodecError::SizeMismatch { expected, found: n });
            }
        }
        Encoding::Packed | Encoding::Delta => unreachable!("handled above"),
    }
    if encoding == Encoding::Lz4Sub && !filter::unsub(&mut pixels, width) {
        return Err(CodecError::Corrupt);
    }
    if cfg!(target_endian = "big") {
        for p in &mut pixels {
            *p = u32::from_le(*p);
        }
    }
    Ok(pixels)
}

/// Copies the pixels of `src` to (`dst_x`, `dst_y`) inside one surface of
/// width `stride`. Source and destination may overlap. The caller guarantees
/// that both rectangles fit inside the surface.
pub fn copy_rect(pixels: &mut [u32], stride: u32, src: vitral_proto::Rect, dst_x: u32, dst_y: u32) {
    let (stride, w) = (stride as usize, src.w as usize);
    let mut copy_row = |row: u32| {
        let from = (src.y + row) as usize * stride + src.x as usize;
        let to = (dst_y + row) as usize * stride + dst_x as usize;
        pixels.copy_within(from..from + w, to);
    };
    if dst_y > src.y {
        (0..src.h).rev().for_each(&mut copy_row);
    } else {
        (0..src.h).for_each(&mut copy_row);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vitral_proto::Rect;

    #[test]
    fn pixels_become_their_little_endian_bytes() {
        assert_eq!(
            pixels_to_bytes(&[0x0102_0304, 0xa0b0_c0d0]),
            [4, 3, 2, 1, 0xd0, 0xc0, 0xb0, 0xa0]
        );
        assert!(pixels_to_bytes(&[]).is_empty());
    }

    #[test]
    fn copy_rect_handles_overlap_both_ways() {
        let mut px: Vec<u32> = (0..16).collect();
        copy_rect(&mut px, 4, Rect::new(0, 1, 4, 3), 0, 0);
        assert_eq!(
            px,
            [4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 12, 13, 14, 15]
        );
        let mut px: Vec<u32> = (0..16).collect();
        copy_rect(&mut px, 4, Rect::new(0, 0, 4, 3), 0, 1);
        assert_eq!(px, [0, 1, 2, 3, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
    }

    #[test]
    fn flat_color_compresses_and_round_trips() {
        let pixels = vec![0x0033_6699; 64 * 64];
        let (enc, data) = encode(&pixels, 64, Policy::PreferLz4);
        assert_eq!(enc, Encoding::Lz4);
        assert!(data.len() < pixels.len());
        assert_eq!(decode(enc, &data, pixels.len(), 64).unwrap(), pixels);
    }

    #[test]
    fn a_gradient_is_smaller_after_the_spatial_filter_and_exact() {
        let width = 256u32;
        let pixels: Vec<u32> = (0..width * 64)
            .map(|i| {
                let x = i % width;
                x | (x << 8) | (x << 16)
            })
            .collect();
        let (filtered, small) = encode(&pixels, width, Policy::PreferFiltered);
        let (_, plain) = encode(&pixels, width, Policy::PreferLz4);
        assert_eq!(filtered, Encoding::Lz4Sub);
        assert!(small.len() < plain.len());
        assert_eq!(
            decode(filtered, &small, pixels.len(), width).unwrap(),
            pixels
        );
    }

    /// Text-like rows: a few flat colours with sharp edges, irregular.
    fn text_like(width: u32, rows: u32) -> Vec<u32> {
        let mut seed = 99u32;
        let mut runs = Vec::new();
        (0..width * rows)
            .map(|i| {
                if i % width == 0 {
                    runs.clear();
                }
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let ink =
                    (seed >> 16) % 9 == 0 || runs.last() == Some(&true) && (seed >> 20) % 3 != 0;
                runs.push(ink);
                if ink && (i / width) % 20 < 14 {
                    0x00d4_d4d4
                } else {
                    0x001e_1e1e
                }
            })
            .collect()
    }

    #[test]
    fn the_smaller_way_is_kept_and_exact() {
        // Small enough to be compressed both ways, and large enough to be
        // chosen from a sample of rows.
        for (width, rows) in [(240, 60), (1920, 120)] {
            let pixels = text_like(width, rows);
            let (encoding, data) = encode(&pixels, width, Policy::PreferFiltered);
            let plain = lz4_flex::block::compress_prepend_size(&pixels_to_bytes(&pixels));
            let sub = lz4_flex::block::compress_prepend_size(&filter::sub(&pixels, width));
            if width == 240 {
                assert_eq!(data.len(), plain.len().min(sub.len()), "{width}x{rows}");
            } else {
                // A sample may miss, but never by much.
                assert!(data.len() <= plain.len().min(sub.len()) * 11 / 10);
            }
            assert_eq!(
                decode(encoding, &data, pixels.len(), width).unwrap(),
                pixels
            );
        }
    }

    #[test]
    fn a_large_gradient_is_filtered_by_its_sample() {
        let width = 1024u32;
        let pixels: Vec<u32> = (0..width * 128)
            .map(|i| {
                let x = (i % width) / 4;
                x | (x << 8) | (x << 16)
            })
            .collect();
        let (encoding, data) = encode(&pixels, width, Policy::PreferFiltered);
        assert_eq!(encoding, Encoding::Lz4Sub);
        assert_eq!(
            decode(encoding, &data, pixels.len(), width).unwrap(),
            pixels
        );
    }

    #[test]
    fn noise_falls_back_to_raw() {
        let mut x = 0x1234_5678u32;
        let pixels: Vec<u32> = (0..4096)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x
            })
            .collect();
        let (enc, data) = encode(&pixels, 64, Policy::PreferLz4);
        assert_eq!(enc, Encoding::Raw);
        assert_eq!(decode(enc, &data, pixels.len(), 64).unwrap(), pixels);
    }

    #[test]
    fn lying_size_header_is_rejected_before_allocating() {
        let mut data = (u32::MAX).to_le_bytes().to_vec();
        data.extend_from_slice(&[0; 8]);
        assert!(matches!(
            decode(Encoding::Lz4, &data, 16, 16),
            Err(CodecError::SizeMismatch { .. })
        ));
    }

    #[test]
    fn corrupt_block_is_rejected() {
        let pixels = vec![7u32; 256];
        let (_, mut data) = encode(&pixels, 16, Policy::PreferLz4);
        data.truncate(data.len() - 2);
        assert!(decode(Encoding::Lz4, &data, pixels.len(), 16).is_err());
    }

    #[test]
    fn overflowing_pixel_count_is_rejected() {
        assert!(matches!(
            decode(Encoding::Raw, &[], usize::MAX, 1),
            Err(CodecError::Corrupt)
        ));
    }
}
