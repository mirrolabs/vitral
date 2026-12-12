// SPDX-License-Identifier: AGPL-3.0-only
//! Pictures as video encoders take them, and what they give back: XRGB
//! turned into NV12 (BT.709, limited range, as for high-definition video),
//! and which encoder is the one asked for.

/// Grid of active square tiles whose pixels must be converted into an existing
/// NV12 frame; inactive tiles keep their previous NV12 bytes untouched so the
/// video encoder emits skip blocks outside moving regions.
#[derive(Clone, Copy)]
pub struct TileMask<'a> {
    /// Tile side in pixels (must be even and at least 2).
    pub tile: usize,
    pub columns: usize,
    pub rows: usize,
    /// Row-major `columns * rows` flags (`true` = convert this tile).
    pub shown: &'a [bool],
}

/// Number of bytes needed for an NV12 frame of `width` by `height` (both even),
/// or `None` if dimensions are odd, empty, or overflow.
pub fn required_len(width: usize, height: usize) -> Option<usize> {
    if width == 0 || height == 0 || width % 2 != 0 || height % 2 != 0 {
        return None;
    }
    let luma = width.checked_mul(height)?;
    luma.checked_add(luma / 2)
}

/// Writes the XRGB picture `pixels`, `width` by `height` (both even), directly
/// into `out` as NV12 (BT.709 limited range): a plane of luma followed by
/// interleaved Cb/Cr for each 2x2 block. Returns false if sizes do not match.
pub fn from_xrgb_into(pixels: &[u32], width: usize, height: usize, out: &mut [u8]) -> bool {
    let Some(total_len) = required_len(width, height) else {
        return false;
    };
    let luma_len = width * height;
    if pixels.len() != luma_len || out.len() != total_len {
        return false;
    }
    let (y_plane, uv_plane) = out.split_at_mut(luma_len);
    // Large pictures in as many even-row bands as the pool has threads (up to
    // 12), reading each 4K pixel only once in L1 cache.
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

/// Writes the XRGB picture `pixels`, `width` by `height` (both even), into
/// `out` as NV12: a plane of luma, then interleaved Cb and Cr for each 2x2
/// block. Returns false if the sizes do not match.
pub fn from_xrgb(pixels: &[u32], width: usize, height: usize, out: &mut Vec<u8>) -> bool {
    let Some(total_len) = required_len(width, height) else {
        return false;
    };
    if pixels.len() != width * height {
        return false;
    }
    out.resize(total_len, 0);
    from_xrgb_into(pixels, width, height, out)
}

/// Updates only the active tiles of `mask` inside an already-initialized NV12
/// buffer `out`, leaving inactive tiles bit-for-bit identical to the previous
/// frame. Returns false if dimensions or mask geometry do not match.
pub fn from_xrgb_masked_into(
    pixels: &[u32],
    width: usize,
    height: usize,
    mask: TileMask<'_>,
    out: &mut [u8],
) -> bool {
    let Some(total_len) = required_len(width, height) else {
        return false;
    };
    let luma_len = width * height;
    if pixels.len() != luma_len
        || out.len() != total_len
        || mask.tile < 2
        || mask.tile % 2 != 0
        || mask.columns != width.div_ceil(mask.tile)
        || mask.rows != height.div_ceil(mask.tile)
        || mask.shown.len() != mask.columns * mask.rows
    {
        return false;
    }
    let (y_plane, uv_plane) = out.split_at_mut(luma_len);
    let tile = mask.tile;
    let cols = mask.columns;
    let active: usize = mask.shown.iter().filter(|&&s| s).count();
    if active == 0 {
        return true;
    }
    let cores = rayon::current_num_threads().min(12);
    let y_tile_stride = tile * width;
    let uv_tile_stride = (tile / 2) * width;
    if active >= 32 && cores > 1 && mask.rows > 1 {
        let band_tile_rows = mask.rows.div_ceil(cores);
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

/// Converts every contiguous run of active tiles within one tile row into
/// `y_band` and `uv_band`.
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

/// Single-pass fused 2-row XRGB-to-NV12 conversion: reads every input pixel
/// once to emit both luma rows and their shared 2x2 chroma row, cutting memory
/// traffic in half and letting LLVM vectorize 8-pixel blocks cleanly.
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

/// Converts an even-length horizontal span of two adjacent XRGB rows into two
/// luma spans and one interleaved Cb/Cr span.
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
        for k in 0..4 {
            let i = k * 2;
            let a = rgb(p0[i]);
            let b = rgb(p0[i + 1]);
            let c = rgb(p1[i]);
            let d = rgb(p1[i + 1]);
            dy0[i] = luma(a);
            dy0[i + 1] = luma(b);
            dy1[i] = luma(c);
            dy1[i + 1] = luma(d);
            let (cb, cr) = chroma((
                (a.0 + b.0 + c.0 + d.0) >> 2,
                (a.1 + b.1 + c.1 + d.1) >> 2,
                (a.2 + b.2 + c.2 + d.2) >> 2,
            ));
            duv[i] = cb;
            duv[i + 1] = cr;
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

/// BT.709 luma in limited range, from 8-bit RGB, coefficients scaled by 256.
/// For all 8-bit channels `0..=255`, the result is mathematically in `16..=235`.
#[inline(always)]
fn luma((r, g, b): (i32, i32, i32)) -> u8 {
    (((47 * r + 157 * g + 16 * b + 128) >> 8) + 16) as u8
}

/// BT.709 Cb and Cr in limited range; each row of coefficients sums to zero,
/// so greys have no color. For all 8-bit channels `0..=255`, both outputs are
/// mathematically in `16..=240`.
#[inline(always)]
fn chroma((r, g, b): (i32, i32, i32)) -> (u8, u8) {
    let cb = ((-26 * r - 86 * g + 112 * b + 128) >> 8) + 128;
    let cr = ((112 * r - 102 * g - 10 * b + 128) >> 8) + 128;
    (cb as u8, cr as u8)
}

/// Whether the encoder called `name` is the one asked for, if one is: by a
/// part of its name, in any case, such as `nvidia` or `quick sync`.
pub fn wanted(name: &str, only: Option<&str>) -> bool {
    only.is_none_or(|part| name.to_lowercase().contains(&part.trim().to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_white_and_red_take_their_bt709_values() {
        let mut out = Vec::new();
        assert!(from_xrgb(&[0x00ff_ffff; 4], 2, 2, &mut out));
        assert_eq!(out, [235, 235, 235, 235, 128, 128]);
        assert!(from_xrgb(&[0; 4], 2, 2, &mut out));
        assert_eq!(out, [16, 16, 16, 16, 128, 128]);
        assert!(from_xrgb(&[0x00ff_0000; 4], 2, 2, &mut out));
        assert_eq!(out[..4], [63, 63, 63, 63]);
        assert!(out[5] > 230 && out[4] < 110, "{out:?}");
    }

    #[test]
    fn a_large_picture_in_bands_is_the_same_as_in_one() {
        let (w, h) = (640, 482);
        let pixels: Vec<u32> = (0..w * h)
            .map(|i| (i as u32).wrapping_mul(2_654_435_761) & 0x00ff_ffff)
            .collect();
        let mut banded = Vec::new();
        assert!(from_xrgb(&pixels, w, h, &mut banded));
        let mut whole = vec![0u8; w * h * 3 / 2];
        let (y, uv) = whole.split_at_mut(w * h);
        convert_band(&pixels, w, y, uv);
        assert_eq!(banded, whole);
    }

    #[test]
    fn odd_or_mismatched_sizes_are_refused() {
        let mut out = Vec::new();
        assert!(!from_xrgb(&[0; 6], 3, 2, &mut out));
        assert!(!from_xrgb(&[0; 3], 2, 2, &mut out));
    }

    #[test]
    fn an_encoder_is_asked_for_by_a_part_of_its_name() {
        let name = "NVIDIA H.264 Encoder MFT";
        assert!(wanted(name, None));
        assert!(wanted(name, Some("nvidia")));
        assert!(wanted(
            "Intel® Quick Sync Video H.264 Encoder MFT",
            Some(" Quick Sync ")
        ));
        assert!(!wanted(name, Some("intel")));
    }

    #[test]
    fn single_pass_nv12_matches_reference_formula_across_widths_and_extremes() {
        // Verify exact BT.709 limited-range bounds across all 8 RGB corners.
        for &r in &[0i32, 255] {
            for &g in &[0i32, 255] {
                for &b in &[0i32, 255] {
                    let y = luma((r, g, b));
                    let (cb, cr) = chroma((r, g, b));
                    assert!((16..=235).contains(&y), "y={y} for ({r},{g},{b})");
                    assert!((16..=240).contains(&cb), "cb={cb} for ({r},{g},{b})");
                    assert!((16..=240).contains(&cr), "cr={cr} for ({r},{g},{b})");
                }
            }
        }
        // Check non-multiple-of-8 widths (remainder tail) and direct slice output.
        for (w, h) in [(2, 2), (6, 4), (10, 6), (34, 18)] {
            let pixels: Vec<u32> = (0..w * h)
                .map(|i| {
                    (i as u32)
                        .wrapping_mul(1_664_525)
                        .wrapping_add(1_013_904_223)
                        & 0x00ff_ffff
                })
                .collect();
            let mut out = vec![0u8; required_len(w, h).unwrap()];
            assert!(from_xrgb_into(&pixels, w, h, &mut out));
            let mut expected = vec![0u8; w * h * 3 / 2];
            for (i, &p) in pixels.iter().enumerate() {
                expected[i] = luma(rgb(p));
            }
            let uv = &mut expected[w * h..];
            for y in (0..h).step_by(2) {
                for x in (0..w).step_by(2) {
                    let c0 = rgb(pixels[y * w + x]);
                    let c1 = rgb(pixels[y * w + x + 1]);
                    let c2 = rgb(pixels[(y + 1) * w + x]);
                    let c3 = rgb(pixels[(y + 1) * w + x + 1]);
                    let (cb, cr) = chroma((
                        (c0.0 + c1.0 + c2.0 + c3.0) / 4,
                        (c0.1 + c1.1 + c2.1 + c3.1) / 4,
                        (c0.2 + c1.2 + c2.2 + c3.2) / 4,
                    ));
                    let idx = (y / 2) * w + x;
                    uv[idx] = cb;
                    uv[idx + 1] = cr;
                }
            }
            assert_eq!(out, expected, "mismatch for {w}x{h}");
        }
    }

    #[test]
    fn masked_nv12_updates_only_active_tiles_and_preserves_rest() {
        // Non-multiple-of-32 dimensions (70x40 -> 3x2 tiles of 32px) to test
        // edge clipping and partial tile updates.
        let (w, h, tile) = (70, 40, 32);
        let old_px = vec![0x0010_2030; w * h];
        let new_px: Vec<u32> = (0..w * h)
            .map(|i| 0x00a0_4020u32.wrapping_add((i as u32) * 0x0001_0203) & 0x00ff_ffff)
            .collect();
        let mut base = Vec::new();
        let mut full_new = Vec::new();
        assert!(from_xrgb(&old_px, w, h, &mut base));
        assert!(from_xrgb(&new_px, w, h, &mut full_new));

        // Activate only tiles (1, 0) and (2, 1) (right-bottom partial edge).
        let shown = [false, true, false, false, false, true];
        let mask = TileMask {
            tile,
            columns: 3,
            rows: 2,
            shown: &shown,
        };
        let mut masked = base.clone();
        assert!(from_xrgb_masked_into(&new_px, w, h, mask, &mut masked));

        for y in 0..h {
            for x in 0..w {
                let active = shown[(y / tile) * 3 + (x / tile)];
                let expected_y = if active {
                    full_new[y * w + x]
                } else {
                    base[y * w + x]
                };
                assert_eq!(masked[y * w + x], expected_y, "Y mismatch at ({x},{y})");
            }
        }
        let uv_off = w * h;
        for y in (0..h).step_by(2) {
            for x in (0..w).step_by(2) {
                let active = shown[(y / tile) * 3 + (x / tile)];
                let idx = uv_off + (y / 2) * w + x;
                let expected = if active {
                    &full_new[idx..idx + 2]
                } else {
                    &base[idx..idx + 2]
                };
                assert_eq!(&masked[idx..idx + 2], expected, "UV mismatch at ({x},{y})");
            }
        }

        // Empty mask leaves buffer untouched; full mask matches full conversion.
        let mut untouched = base.clone();
        let empty = TileMask {
            tile,
            columns: 3,
            rows: 2,
            shown: &[false; 6],
        };
        assert!(from_xrgb_masked_into(&new_px, w, h, empty, &mut untouched));
        assert_eq!(untouched, base);

        let mut all = base;
        let full = TileMask {
            tile,
            columns: 3,
            rows: 2,
            shown: &[true; 6],
        };
        assert!(from_xrgb_masked_into(&new_px, w, h, full, &mut all));
        assert_eq!(all, full_new);
    }
}
