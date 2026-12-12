// SPDX-License-Identifier: AGPL-3.0-only
//! Copying sub-rectangles and padded video areas out of the kept screen.

use rayon::prelude::*;
use vitral_proto::Rect;
use vitral_video::ActiveTiles;

/// Minimum pixels in a plain copy before waking Rayon: small lossless updates
/// stay single-threaded, while full-frame 1080p/2K/4K video copies finish
/// sub-millisecond under `Latest`'s mutex during 60 Hz scrolling.
const PARALLEL_COPY_PIXELS: usize = 1_500_000;

/// Copies a contiguous slice in parallel across worker threads when large
/// enough to beat single-thread memory bandwidth without Rayon wakeup overhead.
fn parallel_copy(src: &[u32], dst: &mut [u32]) {
    let workers = if src.len() >= PARALLEL_COPY_PIXELS {
        rayon::current_num_threads().min(8)
    } else {
        1
    };
    if workers <= 1 {
        dst.copy_from_slice(src);
        return;
    }
    let chunk = src.len().div_ceil(workers);
    src.par_chunks(chunk)
        .zip(dst.par_chunks_mut(chunk))
        .for_each(|(s, d)| d.copy_from_slice(s));
}

/// Copies `area` from row-major `screen` (`width` pixels wide) into `out`,
/// using a single contiguous slice copy when `area` spans full rows.
pub(in crate::screen) fn copy_area(
    screen: &[u32],
    width: u32,
    area: Rect,
    out: &mut Vec<u32>,
) -> bool {
    let len = area.w as usize * area.h as usize;
    if area.x == 0 && area.w == width {
        let start = area.y as usize * width as usize;
        let Some(src) = screen.get(start..start + len) else {
            return false;
        };
        out.resize(len, 0);
        parallel_copy(src, out);
        return true;
    }
    out.clear();
    out.reserve(len);
    for row in area.y..area.y + area.h {
        let start = row as usize * width as usize + area.x as usize;
        let Some(line) = screen.get(start..start + area.w as usize) else {
            return false;
        };
        out.extend_from_slice(line);
    }
    true
}

/// Copies `area` from row-major `screen` (`w` by `h`) into `out`, repeating
/// the last column and row past the right/bottom edge. Very large (4K+) frames
/// copy rows in parallel so holding `Latest`'s lock stays sub-millisecond.
pub(in crate::screen) fn copy_padded(
    screen: &[u32],
    (w, h): (u32, u32),
    area: Rect,
    out: &mut Vec<u32>,
) {
    let (w, h) = (w as usize, h as usize);
    let (ax, ay, aw, ah) = (
        area.x as usize,
        area.y as usize,
        area.w as usize,
        area.h as usize,
    );
    let len = aw * ah;
    if len == 0 || w == 0 || h == 0 || ax >= w || ay >= h {
        out.clear();
        return;
    }
    out.resize(len, 0);
    if ax == 0 && aw == w && ay + ah <= h {
        let start = ay * w;
        parallel_copy(&screen[start..start + len], out);
        return;
    }
    let x1 = (ax + aw).min(w);
    let copy_w = x1 - ax;
    let copy_rows = |start_row: usize, dst: &mut [u32]| {
        for (i, dst_row) in dst.chunks_exact_mut(aw).enumerate() {
            let src_y = (ay + start_row + i).min(h - 1);
            let line = &screen[src_y * w + ax..src_y * w + x1];
            dst_row[..copy_w].copy_from_slice(line);
            if copy_w < aw {
                dst_row[copy_w..].fill(line[copy_w - 1]);
            }
        }
    };
    let workers = if len >= PARALLEL_COPY_PIXELS && ah >= 4 {
        rayon::current_num_threads().min(ah).min(8)
    } else {
        1
    };
    if workers <= 1 {
        copy_rows(0, out);
    } else {
        let rows_per_worker = ah.div_ceil(workers);
        out.par_chunks_mut(rows_per_worker * aw)
            .enumerate()
            .for_each(|(i, chunk)| copy_rows(i * rows_per_worker, chunk));
    }
}

/// Updates only the active tiles of `mask` inside `out` from row-major `screen`
/// (`w` by `h`), repeating the last column and row past the right/bottom edge.
/// Falls back to a parallel full [`copy_padded`] when `out` does not match
/// `area`, when `mask` geometry mismatches, or when at least 55 % of tiles are
/// active (avoiding long single-thread mutex holds during full-screen scrolling).
pub(in crate::screen) fn copy_padded_masked(
    screen: &[u32],
    (w, h): (u32, u32),
    area: Rect,
    mask: ActiveTiles<'_>,
    out: &mut Vec<u32>,
) {
    let (w_u, h_u) = (w as usize, h as usize);
    let (ax, ay, aw, ah) = (
        area.x as usize,
        area.y as usize,
        area.w as usize,
        area.h as usize,
    );
    let len = aw * ah;
    if len == 0 || w_u == 0 || h_u == 0 || ax >= w_u || ay >= h_u {
        out.clear();
        return;
    }
    let tile = mask.tile as usize;
    let cols = mask.columns as usize;
    let rows = mask.rows as usize;
    let valid_mask = out.len() == len
        && tile > 0
        && cols == aw.div_ceil(tile)
        && rows == ah.div_ceil(tile)
        && mask.shown.len() == cols * rows;
    if !valid_mask {
        copy_padded(screen, (w, h), area, out);
        return;
    }
    let active = mask.shown.iter().filter(|&&s| s).count();
    if active == 0 {
        return;
    }
    if active * 20 >= mask.shown.len() * 11 {
        copy_padded(screen, (w, h), area, out);
        return;
    }
    for (tr, row_mask) in mask.shown.chunks_exact(cols).enumerate() {
        if !row_mask.iter().any(|&on| on) {
            continue;
        }
        let y0 = tr * tile;
        let y1 = (y0 + tile).min(ah);
        let mut c = 0;
        while c < cols {
            if !row_mask[c] {
                c += 1;
                continue;
            }
            let start = c;
            while c < cols && row_mask[c] {
                c += 1;
            }
            let x0 = start * tile;
            let x1 = (c * tile).min(aw);
            let src_x0 = ax + x0;
            for y in y0..y1 {
                let src_y = (ay + y).min(h_u - 1);
                let dst_row = &mut out[y * aw + x0..y * aw + x1];
                let src_row = &screen[src_y * w_u..src_y * w_u + w_u];
                if src_x0 >= w_u {
                    dst_row.fill(src_row[w_u - 1]);
                } else {
                    let copy_end = (ax + x1).min(w_u);
                    let copy_w = copy_end - src_x0;
                    dst_row[..copy_w].copy_from_slice(&src_row[src_x0..copy_end]);
                    if copy_w < dst_row.len() {
                        dst_row[copy_w..].fill(src_row[w_u - 1]);
                    }
                }
            }
        }
    }
}
