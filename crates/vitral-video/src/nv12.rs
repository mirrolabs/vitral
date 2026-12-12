// SPDX-License-Identifier: AGPL-3.0-only
//! Fast parallel XRGB8888-to-NV12 conversion (BT.709 limited range) with
//! optional active-tile skip masking, avoiding GStreamer's CPU `videoconvert`
//! on hardware encoders that accept `NV12` directly.

use crate::ActiveTiles;

/// Number of bytes needed for an NV12 frame of `width` by `height` (both even),
/// or `None` if dimensions are odd, empty, or overflow.
pub(crate) fn required_len(width: usize, height: usize) -> Option<usize> {
    if width == 0 || height == 0 || width % 2 != 0 || height % 2 != 0 {
        return None;
    }
    let luma = width.checked_mul(height)?;
    luma.checked_add(luma / 2)
}

/// Writes XRGB8888 `pixels` (`width` by `height`, both even) directly into
/// `out` as NV12 (BT.709 limited range). Returns `false` if sizes do not match.
pub(crate) fn from_xrgb_into(pixels: &[u32], width: usize, height: usize, out: &mut [u8]) -> bool {
    let Some(total_len) = required_len(width, height) else {
        return false;
    };
    let luma_len = width * height;
    if pixels.len() != luma_len || out.len() != total_len {
        return false;
    }
    let (y_plane, uv_plane) = out.split_at_mut(luma_len);
    let cores = rayon::current_num_threads().min(12);
    let band_rows = (height.div_ceil(cores) + 1) & !1;
    if luma_len >= 256 * 192 && cores > 1 && height > band_rows {
        rayon::scope(|s| {
            let y_chunk = band_rows * width;
            let uv_chunk = (band_rows / 2) * width;
            for ((px_band, y_band), uv_band) in pixels
                .chunks(y_chunk)
                .zip(y_plane.chunks_mut(y_chunk))
                .zip(uv_plane.chunks_mut(uv_chunk))
            {
                s.spawn(move |_| convert_band(px_band, width, y_band, uv_band));
            }
        });
    } else {
        convert_band(pixels, width, y_plane, uv_plane);
    }
    true
}

/// Updates only the active tiles of `mask` inside an already-initialized NV12
/// buffer `out`, leaving inactive tiles bit-for-bit identical to the previous
/// frame so the hardware encoder emits skip blocks outside moving regions.
pub(crate) fn from_xrgb_masked_into(
    pixels: &[u32],
    width: usize,
    height: usize,
    mask: ActiveTiles<'_>,
    out: &mut [u8],
) -> bool {
    let Some(total_len) = required_len(width, height) else {
        return false;
    };
    let luma_len = width * height;
    let tile = mask.tile as usize;
    let cols = mask.columns as usize;
    let rows = mask.rows as usize;
    if pixels.len() != luma_len
        || out.len() != total_len
        || tile < 2
        || tile % 2 != 0
        || cols != width.div_ceil(tile)
        || rows != height.div_ceil(tile)
        || mask.shown.len() != cols * rows
    {
        return false;
    }
    let (y_plane, uv_plane) = out.split_at_mut(luma_len);
    let active: usize = mask.shown.iter().filter(|&&s| s).count();
    if active == 0 {
        return true;
    }
    let cores = rayon::current_num_threads().min(12);
    let y_tile_stride = tile * width;
    let uv_tile_stride = (tile / 2) * width;
    if active >= 128 && cores > 1 && rows > 1 {
        let band_tile_rows = rows.div_ceil(cores);
        let mask_chunk = band_tile_rows * cols;
        let y_chunk = band_tile_rows * y_tile_stride;
        let uv_chunk = band_tile_rows * uv_tile_stride;
        rayon::scope(|s| {
            for (((m_band, px_band), y_band), uv_band) in mask
                .shown
                .chunks(mask_chunk)
                .zip(pixels.chunks(y_chunk))
                .zip(y_plane.chunks_mut(y_chunk))
                .zip(uv_plane.chunks_mut(uv_chunk))
            {
                if m_band.iter().any(|&on| on) {
                    s.spawn(move |_| {
                        for (((tr, px_tr), y_tr), uv_tr) in m_band
                            .chunks_exact(cols)
                            .zip(px_band.chunks(y_tile_stride))
                            .zip(y_band.chunks_mut(y_tile_stride))
                            .zip(uv_band.chunks_mut(uv_tile_stride))
                        {
                            if tr.iter().any(|&on| on) {
                                convert_tile_row(px_tr, width, tile, tr, y_tr, uv_tr);
                            }
                        }
                    });
                }
            }
        });
    } else {
        for (((tr, px_band), y_band), uv_band) in mask
            .shown
            .chunks_exact(cols)
            .zip(pixels.chunks(y_tile_stride))
            .zip(y_plane.chunks_mut(y_tile_stride))
            .zip(uv_plane.chunks_mut(uv_tile_stride))
        {
            if tr.iter().any(|&on| on) {
                convert_tile_row(px_band, width, tile, tr, y_band, uv_band);
            }
        }
    }
    true
}

/// True when `mask` covers strictly less than 80 % of its grid, where partial
/// in-place tile conversion beats a full-frame sweep.
pub(crate) fn worth_masking(mask: ActiveTiles<'_>) -> bool {
    let total = mask.shown.len();
    if total == 0 {
        return false;
    }
    let active = mask.shown.iter().filter(|&&s| s).count();
    active * 5 < total * 4
}

fn convert_tile_row(
    px_band: &[u32],
    width: usize,
    tile: usize,
    row_mask: &[bool],
    y_band: &mut [u8],
    uv_band: &mut [u8],
) {
    let mut c = 0;
    while c < row_mask.len() {
        if !row_mask[c] {
            c += 1;
            continue;
        }
        let start = c;
        while c < row_mask.len() && row_mask[c] {
            c += 1;
        }
        let x0 = start * tile;
        let x1 = (c * tile).min(width);
        let stride = width * 2;
        for ((px_pair, y_pair), uv_row) in px_band
            .chunks_exact(stride)
            .zip(y_band.chunks_exact_mut(stride))
            .zip(uv_band.chunks_exact_mut(width))
        {
            let (row0, row1) = px_pair.split_at(width);
            let (y0, y1) = y_pair.split_at_mut(width);
            convert_row_pair_span(
                &row0[x0..x1],
                &row1[x0..x1],
                &mut y0[x0..x1],
                &mut y1[x0..x1],
                &mut uv_row[x0..x1],
            );
        }
    }
}

fn convert_band(pixels: &[u32], width: usize, y_out: &mut [u8], uv_out: &mut [u8]) {
    let stride = width * 2;
    for ((px_pair, y_pair), uv_row) in pixels
        .chunks_exact(stride)
        .zip(y_out.chunks_exact_mut(stride))
        .zip(uv_out.chunks_exact_mut(width))
    {
        let (row0, row1) = px_pair.split_at(width);
        let (y0, y1) = y_pair.split_at_mut(width);
        convert_row_pair_span(row0, row1, y0, y1, uv_row);
    }
}

fn convert_row_pair_span(
    row0: &[u32],
    row1: &[u32],
    y0: &mut [u8],
    y1: &mut [u8],
    uv_row: &mut [u8],
) {
    let span_len = row0.len();
    let r0_chunks = row0.chunks_exact(8);
    let r1_chunks = row1.chunks_exact(8);
    let y0_chunks = y0.chunks_exact_mut(8);
    let y1_chunks = y1.chunks_exact_mut(8);
    let uv_chunks = uv_row.chunks_exact_mut(8);

    let r0_rem = r0_chunks.remainder();
    let r1_rem = r1_chunks.remainder();
    let tail_start = span_len - r0_rem.len();

    for ((((p0, p1), dy0), dy1), duv) in r0_chunks
        .zip(r1_chunks)
        .zip(y0_chunks)
        .zip(y1_chunks)
        .zip(uv_chunks)
    {
        let (mut r0, mut g0, mut b0) = ([0u16; 8], [0u16; 8], [0u16; 8]);
        let (mut r1, mut g1, mut b1) = ([0u16; 8], [0u16; 8], [0u16; 8]);
        for i in 0..8 {
            let v0 = p0[i];
            r0[i] = ((v0 >> 16) & 0xff) as u16;
            g0[i] = ((v0 >> 8) & 0xff) as u16;
            b0[i] = (v0 & 0xff) as u16;
            let v1 = p1[i];
            r1[i] = ((v1 >> 16) & 0xff) as u16;
            g1[i] = ((v1 >> 8) & 0xff) as u16;
            b1[i] = (v1 & 0xff) as u16;
        }
        for i in 0..8 {
            dy0[i] = (((47 * r0[i] + 157 * g0[i] + 16 * b0[i] + 128) >> 8) + 16) as u8;
            dy1[i] = (((47 * r1[i] + 157 * g1[i] + 16 * b1[i] + 128) >> 8) + 16) as u8;
        }
        let (mut ar, mut ag, mut ab) = ([0i16; 4], [0i16; 4], [0i16; 4]);
        for k in 0..4 {
            let i = k * 2;
            ar[k] = ((r0[i] + r0[i + 1] + r1[i] + r1[i + 1]) >> 2) as i16;
            ag[k] = ((g0[i] + g0[i + 1] + g1[i] + g1[i + 1]) >> 2) as i16;
            ab[k] = ((b0[i] + b0[i + 1] + b1[i] + b1[i + 1]) >> 2) as i16;
        }
        let (mut cb, mut cr) = ([0u8; 4], [0u8; 4]);
        for k in 0..4 {
            cb[k] = (((-26 * ar[k] - 86 * ag[k] + 112 * ab[k] + 128) >> 8) + 128) as u8;
            cr[k] = (((112 * ar[k] - 102 * ag[k] - 10 * ab[k] + 128) >> 8) + 128) as u8;
        }
        for k in 0..4 {
            duv[k * 2] = cb[k];
            duv[k * 2 + 1] = cr[k];
        }
    }

    let dy0_rem = &mut y0[tail_start..];
    let dy1_rem = &mut y1[tail_start..];
    let duv_rem = &mut uv_row[tail_start..];
    for ((((p0, p1), dy0), dy1), duv) in r0_rem
        .chunks_exact(2)
        .zip(r1_rem.chunks_exact(2))
        .zip(dy0_rem.chunks_exact_mut(2))
        .zip(dy1_rem.chunks_exact_mut(2))
        .zip(duv_rem.chunks_exact_mut(2))
    {
        let a = rgb(p0[0]);
        let b = rgb(p0[1]);
        let c = rgb(p1[0]);
        let d = rgb(p1[1]);
        dy0[0] = luma(a);
        dy0[1] = luma(b);
        dy1[0] = luma(c);
        dy1[1] = luma(d);
        let (cb, cr) = chroma((
            (a.0 + b.0 + c.0 + d.0) >> 2,
            (a.1 + b.1 + c.1 + d.1) >> 2,
            (a.2 + b.2 + c.2 + d.2) >> 2,
        ));
        duv[0] = cb;
        duv[1] = cr;
    }
}

#[inline(always)]
fn rgb(p: u32) -> (i32, i32, i32) {
    (
        ((p >> 16) & 0xff) as i32,
        ((p >> 8) & 0xff) as i32,
        (p & 0xff) as i32,
    )
}

#[inline(always)]
fn luma((r, g, b): (i32, i32, i32)) -> u8 {
    (((47 * r + 157 * g + 16 * b + 128) >> 8) + 16) as u8
}

#[inline(always)]
fn chroma((r, g, b): (i32, i32, i32)) -> (u8, u8) {
    let cb = ((-26 * r - 86 * g + 112 * b + 128) >> 8) + 128;
    let cr = ((112 * r - 102 * g - 10 * b + 128) >> 8) + 128;
    (cb as u8, cr as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_and_masked_nv12_match_bt709_reference() {
        let (w, h, tile) = (70, 40, 32);
        let old_px = vec![0x0010_2030; w * h];
        let new_px: Vec<u32> = (0..w * h)
            .map(|i| 0x00a0_4020u32.wrapping_add((i as u32) * 0x0001_0203) & 0x00ff_ffff)
            .collect();
        let mut base = vec![0u8; required_len(w, h).unwrap()];
        let mut full = vec![0u8; required_len(w, h).unwrap()];
        assert!(from_xrgb_into(&old_px, w, h, &mut base));
        assert!(from_xrgb_into(&new_px, w, h, &mut full));

        let shown = [false, true, false, false, false, true];
        let mask = ActiveTiles {
            tile: tile as u32,
            columns: 3,
            rows: 2,
            shown: &shown,
        };
        assert!(worth_masking(mask));
        let mut masked = base.clone();
        assert!(from_xrgb_masked_into(&new_px, w, h, mask, &mut masked));
        for y in 0..h {
            for x in 0..w {
                let active = shown[(y / tile) * 3 + (x / tile)];
                let exp = if active {
                    full[y * w + x]
                } else {
                    base[y * w + x]
                };
                assert_eq!(masked[y * w + x], exp);
            }
        }
    }

    #[test]
    fn vectorized_u16_nv12_matches_scalar_i32_for_extremes_and_full_spectrum() {
        // Test exact bit-for-bit equality across all channel extremes plus a
        // dense sweep of RGB triples covering both 8-pixel SIMD blocks and tail.
        let mut row0 = vec![
            0x0000_0000,
            0x00ff_ffff,
            0x00ff_0000,
            0x0000_ff00,
            0x0000_00ff,
            0x00ff_ff00,
            0x00ff_00ff,
            0x0000_ffff,
            0x007f_8081,
            0x00fe_017f,
        ];
        let mut row1 = vec![
            0x00ff_ffff,
            0x0000_0000,
            0x0000_ffff,
            0x00ff_00ff,
            0x00ff_ff00,
            0x0000_00ff,
            0x0000_ff00,
            0x00ff_0000,
            0x0001_fe80,
            0x0080_7f01,
        ];
        for i in 0u32..512 {
            let r = (i.wrapping_mul(37)) & 0xff;
            let g = (i.wrapping_mul(73) + 17) & 0xff;
            let b = (i.wrapping_mul(131) + 91) & 0xff;
            row0.push((r << 16) | (g << 8) | b);
            row1.push((b << 16) | (r << 8) | g);
        }
        let w = row0.len();
        let mut y0 = vec![0u8; w];
        let mut y1 = vec![0u8; w];
        let mut uv = vec![0u8; w];
        convert_row_pair_span(&row0, &row1, &mut y0, &mut y1, &mut uv);
        for k in 0..w / 2 {
            let i = k * 2;
            let a = rgb(row0[i]);
            let b = rgb(row0[i + 1]);
            let c = rgb(row1[i]);
            let d = rgb(row1[i + 1]);
            assert_eq!(y0[i], luma(a));
            assert_eq!(y0[i + 1], luma(b));
            assert_eq!(y1[i], luma(c));
            assert_eq!(y1[i + 1], luma(d));
            let (cb, cr) = chroma((
                (a.0 + b.0 + c.0 + d.0) >> 2,
                (a.1 + b.1 + c.1 + d.1) >> 2,
                (a.2 + b.2 + c.2 + d.2) >> 2,
            ));
            assert_eq!(uv[i], cb);
            assert_eq!(uv[i + 1], cr);
        }
    }
}
