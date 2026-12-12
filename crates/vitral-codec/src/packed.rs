// SPDX-License-Identifier: AGPL-3.0-only
//! Compact lossless encodings for [`vitral_proto::Encoding::Packed`].
//!
//! Strips the unused top byte shared by XRGB8888 pixels and selects the most
//! compact bit-exact representation:
//! - Solid fill (`TAG_SOLID`): 5 bytes total for any single-colour rectangle.
//! - Indexed UI palette (`TAG_PALETTE_RAW` / `TAG_PALETTE_LZ4`): 1, 2 or 4 bits
//!   per pixel for rectangles with 2 to 16 unique colours (code editors, menus,
//!   terminals, flat web UI), shrinking updates 5x to 25x before decoding in
//!   microseconds.
//! - 24-bit planar green-subtract + horizontal delta (`TAG_PLANAR_LZ4` /
//!   `TAG_PLANAR_ZSTD`): stores `[G][R - G][B - G]` planes with row-wise `Sub`
//!   prediction (no dead `X` byte; greyscale and neutral UI anti-aliasing turn
//!   the two chroma planes to zeros) compressed with LZ4 or Zstandard.

use crate::CodecError;

const TAG_SOLID: u8 = 0;
const TAG_PALETTE_RAW: u8 = 1;
const TAG_PALETTE_LZ4: u8 = 2;
const TAG_PLANAR_LZ4: u8 = 3;
const TAG_PLANAR_ZSTD: u8 = 4;
const TAG_PLANAR_ZSTD_DICT: u8 = 5;

/// Maximum palette size for indexed UI packing (4 bits per pixel).
const MAX_PALETTE: usize = 16;
/// Minimum pixels before using plain Zstandard on planar RGB under compact policy.
#[cfg(feature = "zstd-encode")]
const PLANAR_ZSTD_FROM: usize = 4096;
/// Pixel range where the built-in 16 KiB desktop/UI dictionary outperforms
/// plain Zstandard on anti-aliased text and small-to-medium UI bands.
#[cfg(feature = "zstd-encode")]
const PLANAR_DICT_MIN: usize = 1024;
#[cfg(feature = "zstd-encode")]
const PLANAR_DICT_MAX: usize = 65_536;

/// Tries to pack `pixels` as a solid colour or 2..=16 colour indexed palette.
/// Returns `None` as soon as a 17th unique colour or mixed top byte is seen.
pub(crate) fn try_palette(pixels: &[u32]) -> Option<Vec<u8>> {
    let &first = pixels.first()?;
    let top = (first >> 24) as u8;
    let mut palette = [0u32; MAX_PALETTE];
    palette[0] = first;
    let mut count = 1usize;
    let mut last_px = first;
    let mut last_idx = 0u8;
    let mut indices = Vec::with_capacity(pixels.len());

    for &px in pixels {
        if px == last_px {
            indices.push(last_idx);
            continue;
        }
        if (px >> 24) as u8 != top {
            return None;
        }
        let idx = if let Some(pos) = palette[..count].iter().position(|&c| c == px) {
            pos as u8
        } else {
            if count >= MAX_PALETTE {
                return None;
            }
            let pos = count as u8;
            palette[count] = px;
            count += 1;
            pos
        };
        last_px = px;
        last_idx = idx;
        indices.push(idx);
    }

    if count == 1 {
        let [b, g, r, _] = first.to_le_bytes();
        return Some(vec![TAG_SOLID, top, b, g, r]);
    }

    let packed = pack_indices(&indices, count);
    let compressed = lz4_flex::block::compress(&packed);
    let (tag, body) = if compressed.len() < packed.len() {
        (TAG_PALETTE_LZ4, compressed)
    } else {
        (TAG_PALETTE_RAW, packed)
    };
    let mut out = Vec::with_capacity(3 + count * 3 + body.len());
    out.push(tag);
    out.push(top);
    out.push((count - 1) as u8);
    for &c in &palette[..count] {
        let [b, g, r, _] = c.to_le_bytes();
        out.extend_from_slice(&[b, g, r]);
    }
    out.extend_from_slice(&body);
    Some(out)
}

/// Encodes `pixels` (`width` per row) as 24-bit planar green-subtract +
/// horizontal delta, compressed with Zstandard (optionally with the UI
/// dictionary on slow/compact links) or LZ4, keeping whichever is smallest.
pub(crate) fn encode_planar(
    pixels: &[u32],
    width: u32,
    use_zstd: bool,
    use_dict: bool,
) -> Option<Vec<u8>> {
    let &first = pixels.first()?;
    let top = (first >> 24) as u8;
    let planes = to_planar_sub(pixels, width, top)?;
    let wrap = |tag: u8, body: Vec<u8>| {
        let mut out = Vec::with_capacity(2 + body.len());
        out.push(tag);
        out.push(top);
        out.extend_from_slice(&body);
        out
    };
    #[cfg(feature = "zstd-encode")]
    if use_zstd {
        let dict_cand = (use_dict && (PLANAR_DICT_MIN..=PLANAR_DICT_MAX).contains(&pixels.len()))
            .then(|| crate::zstd::encode_with_ui_dict(&planes))
            .flatten()
            .map(|z| wrap(TAG_PLANAR_ZSTD_DICT, z));
        let plain_cand = (pixels.len() >= PLANAR_ZSTD_FROM)
            .then(|| crate::zstd::encode(&planes))
            .flatten()
            .map(|z| wrap(TAG_PLANAR_ZSTD, z));
        match (dict_cand, plain_cand) {
            (Some(d), Some(p)) => return Some(if d.len() < p.len() { d } else { p }),
            (Some(d), None) => {
                let lz4 = wrap(TAG_PLANAR_LZ4, lz4_flex::block::compress(&planes));
                return Some(if d.len() < lz4.len() { d } else { lz4 });
            }
            (None, Some(p)) => return Some(p),
            (None, None) => {}
        }
    }
    #[cfg(not(feature = "zstd-encode"))]
    let _ = (use_zstd, use_dict);

    Some(wrap(TAG_PLANAR_LZ4, lz4_flex::block::compress(&planes)))
}

/// The features `data`'s form needs besides `PACKED`, for
/// [`crate::packed_needs`].
pub(crate) fn needs(data: &[u8]) -> u32 {
    use vitral_proto::caps;
    match data.first() {
        Some(&TAG_PLANAR_ZSTD) => caps::ZSTD,
        Some(&TAG_PLANAR_ZSTD_DICT) => caps::ZSTD | caps::ZSTD_DICT,
        _ => 0,
    }
}

/// The planes [`encode_planar`] compresses, for [`crate::planar_planes`].
pub(crate) fn planes(pixels: &[u32], width: u32) -> Option<Vec<u8>> {
    let &first = pixels.first()?;
    to_planar_sub(pixels, width, (first >> 24) as u8)
}

/// Fast 8-row sample size estimate for planar LZ4 vs plain/sub LZ4.
pub(crate) fn sample_planar_lz4(pixels: &[u32], width: u32, sample_rows: u32) -> Option<usize> {
    let &first = pixels.first()?;
    let top = (first >> 24) as u8;
    let width = width.max(1) as usize;
    let rows = pixels.len() / width;
    if rows == 0 {
        return None;
    }
    let step = (rows / sample_rows.max(1) as usize).max(1);
    let mut total = 0usize;
    for y in (0..rows).step_by(step) {
        let row = &pixels[y * width..(y + 1) * width];
        let planes = to_planar_sub(row, width as u32, top)?;
        total += lz4_flex::block::compress(&planes).len();
    }
    Some(total)
}

/// Decodes `Encoding::Packed` bytes into `expected_pixels` XRGB8888 values.
/// Strictly bounds-checked against hostile peer input.
pub(crate) fn decode(
    data: &[u8],
    expected_pixels: usize,
    width: u32,
) -> Result<Vec<u32>, CodecError> {
    if expected_pixels == 0 {
        return Err(CodecError::Corrupt);
    }
    let (&tag, rest) = data.split_first().ok_or(CodecError::Corrupt)?;
    let (&top, rest) = rest.split_first().ok_or(CodecError::Corrupt)?;
    match tag {
        TAG_SOLID => {
            if rest.len() != 3 {
                return Err(CodecError::Corrupt);
            }
            let color = u32::from_le_bytes([rest[0], rest[1], rest[2], top]);
            Ok(vec![color; expected_pixels])
        }
        TAG_PALETTE_RAW | TAG_PALETTE_LZ4 => {
            decode_palette(tag == TAG_PALETTE_LZ4, top, rest, expected_pixels)
        }
        TAG_PLANAR_LZ4 | TAG_PLANAR_ZSTD | TAG_PLANAR_ZSTD_DICT => {
            decode_planar(tag, top, rest, expected_pixels, width)
        }
        _ => Err(CodecError::Corrupt),
    }
}

fn decode_palette(
    compressed: bool,
    top: u8,
    rest: &[u8],
    expected_pixels: usize,
) -> Result<Vec<u32>, CodecError> {
    let (&count_m1, rest) = rest.split_first().ok_or(CodecError::Corrupt)?;
    let count = usize::from(count_m1) + 1;
    if !(2..=MAX_PALETTE).contains(&count) {
        return Err(CodecError::Corrupt);
    }
    let pal_bytes = count * 3;
    let (pal_raw, body) = rest
        .split_at_checked(pal_bytes)
        .ok_or(CodecError::Corrupt)?;
    let mut palette = [0u32; MAX_PALETTE];
    for (slot, rgb) in palette[..count].iter_mut().zip(pal_raw.chunks_exact(3)) {
        *slot = u32::from_le_bytes([rgb[0], rgb[1], rgb[2], top]);
    }
    let packed_len = packed_index_len(expected_pixels, count);
    let unpacked;
    let packed: &[u8] = if compressed {
        let mut buf = vec![0u8; packed_len];
        let n =
            lz4_flex::block::decompress_into(body, &mut buf).map_err(|_| CodecError::Corrupt)?;
        if n != packed_len {
            return Err(CodecError::Corrupt);
        }
        unpacked = buf;
        &unpacked
    } else {
        if body.len() != packed_len {
            return Err(CodecError::Corrupt);
        }
        body
    };
    unpack_indices(packed, &palette[..count], expected_pixels)
}

fn decode_planar(
    tag: u8,
    top: u8,
    body: &[u8],
    expected_pixels: usize,
    width: u32,
) -> Result<Vec<u32>, CodecError> {
    let plane_total = expected_pixels.checked_mul(3).ok_or(CodecError::Corrupt)?;
    let mut planes = vec![0u8; plane_total];
    match tag {
        TAG_PLANAR_ZSTD => crate::zstd::decode(body, &mut planes)?,
        TAG_PLANAR_ZSTD_DICT => crate::zstd::decode_with_ui_dict(body, &mut planes)?,
        _ => {
            let n = lz4_flex::block::decompress_into(body, &mut planes)
                .map_err(|_| CodecError::Corrupt)?;
            if n != plane_total {
                return Err(CodecError::Corrupt);
            }
        }
    }
    Ok(from_planar_sub(&planes, expected_pixels, width, top))
}

fn bits_per_index(count: usize) -> usize {
    if count <= 2 {
        1
    } else if count <= 4 {
        2
    } else {
        4
    }
}

fn packed_index_len(pixels: usize, count: usize) -> usize {
    let per_byte = 8 / bits_per_index(count);
    pixels.div_ceil(per_byte)
}

fn pack_indices(indices: &[u8], count: usize) -> Vec<u8> {
    let bpi = bits_per_index(count);
    let per_byte = 8 / bpi;
    let mut out = Vec::with_capacity(indices.len().div_ceil(per_byte));
    for chunk in indices.chunks(per_byte) {
        let mut byte = 0u8;
        for (i, &idx) in chunk.iter().enumerate() {
            byte |= idx << (i * bpi);
        }
        out.push(byte);
    }
    out
}

fn unpack_indices(
    packed: &[u8],
    palette: &[u32],
    expected_pixels: usize,
) -> Result<Vec<u32>, CodecError> {
    let count = palette.len();
    let bpi = bits_per_index(count);
    let per_byte = 8 / bpi;
    let mask = (1u8 << bpi) - 1;
    let mut out = Vec::with_capacity(expected_pixels);
    for &byte in packed {
        for i in 0..per_byte {
            if out.len() == expected_pixels {
                break;
            }
            let idx = usize::from((byte >> (i * bpi)) & mask);
            let &color = palette.get(idx).ok_or(CodecError::Corrupt)?;
            out.push(color);
        }
    }
    Ok(out)
}

fn row_width(pixels: usize, width: u32) -> usize {
    let width = width as usize;
    if width > 0 && pixels % width == 0 {
        width
    } else {
        pixels
    }
}

/// Converts `pixels` into 3 contiguous planes `[G][R-G][B-G]` with horizontal
/// `Sub` delta per row. Returns `None` if any pixel has a different top byte.
fn to_planar_sub(pixels: &[u32], width: u32, top: u8) -> Option<Vec<u8>> {
    let n = pixels.len();
    let stride = row_width(n, width);
    let mut out = vec![0u8; n * 3];
    let (g_plane, rest) = out.split_at_mut(n);
    let (rg_plane, bg_plane) = rest.split_at_mut(n);

    for (row_idx, row) in pixels.chunks(stride).enumerate() {
        let off = row_idx * stride;
        let (mut prev_g, mut prev_rg, mut prev_bg) = (0u8, 0u8, 0u8);
        for (x, &px) in row.iter().enumerate() {
            let [b, g, r, a] = px.to_le_bytes();
            if a != top {
                return None;
            }
            let rg = r.wrapping_sub(g);
            let bg = b.wrapping_sub(g);
            g_plane[off + x] = g.wrapping_sub(prev_g);
            rg_plane[off + x] = rg.wrapping_sub(prev_rg);
            bg_plane[off + x] = bg.wrapping_sub(prev_bg);
            prev_g = g;
            prev_rg = rg;
            prev_bg = bg;
        }
    }
    Some(out)
}

/// Reverses [`to_planar_sub`] back into XRGB8888 pixels.
fn from_planar_sub(planes: &[u8], n: usize, width: u32, top: u8) -> Vec<u32> {
    let stride = row_width(n, width);
    let g_plane = &planes[..n];
    let rg_plane = &planes[n..n * 2];
    let bg_plane = &planes[n * 2..n * 3];
    let mut out = vec![0u32; n];

    for row_idx in 0..(n / stride) {
        let off = row_idx * stride;
        let (mut g, mut rg, mut bg) = (0u8, 0u8, 0u8);
        for x in 0..stride {
            g = g.wrapping_add(g_plane[off + x]);
            rg = rg.wrapping_add(rg_plane[off + x]);
            bg = bg.wrapping_add(bg_plane[off + x]);
            let r = rg.wrapping_add(g);
            let b = bg.wrapping_add(g);
            out[off + x] = u32::from_le_bytes([b, g, r, top]);
        }
    }
    out
}

#[cfg(test)]
mod tests;
