// SPDX-License-Identifier: AGPL-3.0-only
//! Finding what changed between the receiver's copy of a layer and its new
//! pixels: bands of changed rows.

use rayon::prelude::*;
use vitral_proto::Rect;

/// Rows of identical pixels that may separate two bands before they are sent
/// as one update; each update costs a message header, so tiny gaps are not
/// worth splitting.
const BAND_GAP: usize = 8;

/// Maximum unchanged padding pixels tolerated when merging two bands into one
/// bounding box instead of sending them separately.
const MAX_GAP_WASTE: usize = 2048;

/// Narrowest band, in pixels, worth checking for wide unchanged horizontal
/// gaps that split left and right screen changes into separate updates.
const COL_SPLIT_MIN: usize = 96;
/// Width of one column bucket when scanning a band for unchanged gaps.
const COL_BUCKET: usize = 32;
/// Consecutive clean column buckets needed to split a band horizontally (64 px).
const COL_GAP_BUCKETS: usize = 2;

/// Minimum pixels in an update before splitting row diffing across threads.
const PARALLEL_PIXELS: u64 = 256 * 1024;

/// The bands of changed pixels of `rect`, in layer coordinates: covers every
/// differing pixel while splitting vertical and horizontal unchanged gaps that
/// would otherwise send large areas of identical desktop pixels.
pub(crate) fn changed_bands(mirror: &[u32], stride: u32, rect: Rect, new: &[u32]) -> Vec<Rect> {
    if rect.is_empty() {
        return Vec::new();
    }
    let workers = if rect.area() >= PARALLEL_PIXELS && rect.h >= 64 {
        rayon::current_num_threads().min(8)
    } else {
        1
    };

    let raw_bands = if workers <= 1 {
        changed_bands_range(mirror, stride as usize, rect, new, 0..rect.h as usize)
    } else {
        let rows = rect.h as usize;
        let chunk = rows.div_ceil(workers);
        // On the pool's threads, started once; parts come back in order.
        let parts: Vec<Vec<(usize, usize, usize, usize)>> = (0..rows.div_ceil(chunk))
            .into_par_iter()
            .map(|i| {
                let start = i * chunk;
                let end = (start + chunk).min(rows);
                changed_bands_range(mirror, stride as usize, rect, new, start..end)
            })
            .collect();
        merge_bands(parts)
    };

    split_horizontal(mirror, stride as usize, rect, new, raw_bands)
        .into_iter()
        .map(|(min_x, max_x, min_y, max_y)| {
            Rect::new(
                rect.x + min_x as u32,
                rect.y + min_y as u32,
                (max_x - min_x + 1) as u32,
                (max_y - min_y + 1) as u32,
            )
        })
        .collect()
}

fn worth_merging(prev: (usize, usize, usize, usize), curr: (usize, usize, usize, usize)) -> bool {
    let gap = curr.2.saturating_sub(prev.3 + 1);
    if gap >= BAND_GAP {
        return false;
    }
    let u_min_x = prev.0.min(curr.0);
    let u_max_x = prev.1.max(curr.1);
    let union_w = u_max_x - u_min_x + 1;
    let prev_w = prev.1 - prev.0 + 1;
    let prev_h = prev.3 - prev.2 + 1;
    let curr_w = curr.1 - curr.0 + 1;
    let curr_h = curr.3 - curr.2 + 1;
    let waste = gap * union_w + (union_w - prev_w) * prev_h + (union_w - curr_w) * curr_h;
    waste <= MAX_GAP_WASTE
}

fn changed_bands_range(
    mirror: &[u32],
    stride: usize,
    rect: Rect,
    new: &[u32],
    rows: std::ops::Range<usize>,
) -> Vec<(usize, usize, usize, usize)> {
    changed_bands_cols(mirror, stride, rect, new, rows, 0..=rect.w as usize - 1)
}

fn changed_bands_cols(
    mirror: &[u32],
    stride: usize,
    rect: Rect,
    new: &[u32],
    rows: std::ops::Range<usize>,
    cols: std::ops::RangeInclusive<usize>,
) -> Vec<(usize, usize, usize, usize)> {
    let w = rect.w as usize;
    let col_start = *cols.start();
    let sub_w = *cols.end() - col_start + 1;
    let mut bands: Vec<(usize, usize, usize, usize)> = Vec::new();
    for row in rows {
        let new_row = &new[row * w + col_start..][..sub_w];
        let old_row =
            &mirror[(rect.y as usize + row) * stride + rect.x as usize + col_start..][..sub_w];
        let Some((first, last)) = row_diff_span(new_row, old_row) else {
            continue;
        };
        let curr = (col_start + first, col_start + last, row, row);
        match bands.last_mut() {
            Some(prev) if worth_merging(*prev, curr) => {
                prev.0 = prev.0.min(curr.0);
                prev.1 = prev.1.max(curr.1);
                prev.3 = row;
            }
            _ => bands.push(curr),
        }
    }
    bands
}

fn merge_bands(parts: Vec<Vec<(usize, usize, usize, usize)>>) -> Vec<(usize, usize, usize, usize)> {
    let mut merged: Vec<(usize, usize, usize, usize)> = Vec::new();
    for part in parts {
        for curr in part {
            match merged.last_mut() {
                Some(prev) if worth_merging(*prev, curr) => {
                    prev.0 = prev.0.min(curr.0);
                    prev.1 = prev.1.max(curr.1);
                    prev.3 = curr.3;
                }
                _ => merged.push(curr),
            }
        }
    }
    merged
}

/// Splits wide bands across runs of at least [`COL_GAP_BUCKETS`] clean columns
/// so simultaneous updates on opposite sides of a monitor do not drag the
/// unchanged middle across the link.
fn split_horizontal(
    mirror: &[u32],
    stride: usize,
    rect: Rect,
    new: &[u32],
    bands: Vec<(usize, usize, usize, usize)>,
) -> Vec<(usize, usize, usize, usize)> {
    let w = rect.w as usize;
    let mut out = Vec::with_capacity(bands.len());
    for (min_x, max_x, min_y, max_y) in bands {
        let bw = max_x - min_x + 1;
        if bw <= COL_SPLIT_MIN {
            out.push((min_x, max_x, min_y, max_y));
            continue;
        }
        let nb = bw.div_ceil(COL_BUCKET);
        let mut dirty = vec![false; nb];
        for row in min_y..=max_y {
            let new_row = &new[row * w..][..w];
            let old_row = &mirror[(rect.y as usize + row) * stride + rect.x as usize..][..w];
            for (b, flag) in dirty.iter_mut().enumerate() {
                if !*flag {
                    let x0 = min_x + b * COL_BUCKET;
                    let x1 = (x0 + COL_BUCKET).min(max_x + 1);
                    if new_row[x0..x1] != old_row[x0..x1] {
                        *flag = true;
                    }
                }
            }
        }
        let mut spans: Vec<(usize, usize)> = Vec::new();
        let mut i = 0;
        while i < nb {
            if !dirty[i] {
                i += 1;
                continue;
            }
            let start = i;
            let mut end = i;
            let mut clean = 0;
            i += 1;
            while i < nb {
                if dirty[i] {
                    end = i;
                    clean = 0;
                } else {
                    clean += 1;
                    if clean >= COL_GAP_BUCKETS {
                        break;
                    }
                }
                i += 1;
            }
            spans.push((start, end));
        }
        if spans.len() <= 1 {
            out.push((min_x, max_x, min_y, max_y));
            continue;
        }
        for (b_start, b_end) in spans {
            let sub_x0 = min_x + b_start * COL_BUCKET;
            let sub_x1 = (min_x + (b_end + 1) * COL_BUCKET - 1).min(max_x);
            out.extend(changed_bands_cols(
                mirror,
                stride,
                rect,
                new,
                min_y..max_y + 1,
                sub_x0..=sub_x1,
            ));
        }
    }
    out
}

/// First and last differing pixel index in a row, scanning 8 pixels (32 bytes)
/// at a time so the compiler can vectorize the inner XOR-OR reduction.
fn row_diff_span(a: &[u32], b: &[u32]) -> Option<(usize, usize)> {
    if a == b {
        return None;
    }
    let w = a.len();
    let mut i = 0;
    while i + 8 <= w {
        let mut diff = 0u32;
        for k in 0..8 {
            diff |= a[i + k] ^ b[i + k];
        }
        if diff != 0 {
            break;
        }
        i += 8;
    }
    let first = i + a[i..]
        .iter()
        .zip(&b[i..])
        .position(|(x, y)| x != y)
        .unwrap_or(0);

    let mut j = w;
    while j >= i + 8 {
        let base = j - 8;
        let mut diff = 0u32;
        for k in 0..8 {
            diff |= a[base + k] ^ b[base + k];
        }
        if diff != 0 {
            break;
        }
        j = base;
    }
    let last = j
        - 1
        - a[..j]
            .iter()
            .rev()
            .zip(b[..j].iter().rev())
            .position(|(x, y)| x != y)
            .unwrap_or(0);
    Some((first, last))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_horizontal_gaps_split_into_separate_rects() {
        let (w, h) = (256usize, 4usize);
        let mirror = vec![0u32; w * h];
        let mut new = mirror.clone();
        for y in 1..3 {
            new[y * w + 2] = 0x112233;
            new[y * w + 250] = 0x445566;
        }
        let bands = changed_bands(&mirror, w as u32, Rect::new(0, 0, w as u32, h as u32), &new);
        assert_eq!(bands, [Rect::new(2, 1, 1, 2), Rect::new(250, 1, 1, 2)]);
    }

    #[test]
    fn vertical_gap_with_large_waste_splits_while_narrow_gap_merges() {
        let (w, h) = (1024usize, 6usize);
        let mirror = vec![0u32; w * h];
        // Opposite corners with 3 clean rows between them: gap < BAND_GAP, but
        // union waste exceeds MAX_GAP_WASTE, so they stay separate.
        let mut wide = mirror.clone();
        wide[0] = 1;
        wide[4 * w + 1000] = 2;
        let split = changed_bands(
            &mirror,
            w as u32,
            Rect::new(0, 0, w as u32, h as u32),
            &wide,
        );
        assert_eq!(split, [Rect::new(0, 0, 1, 1), Rect::new(1000, 4, 1, 1)]);

        // A narrow 4 px strip with 2 clean rows wastes 8 px <= MAX_GAP_WASTE and merges.
        let mut narrow = mirror.clone();
        narrow[10] = 1;
        narrow[13] = 1;
        narrow[3 * w + 10] = 2;
        let merged = changed_bands(
            &mirror,
            w as u32,
            Rect::new(0, 0, w as u32, h as u32),
            &narrow,
        );
        assert_eq!(merged, [Rect::new(10, 0, 4, 4)]);
    }

    #[test]
    fn diff_with_offset_rect_stays_pixel_exact() {
        let stride = 256usize;
        let mut mirror = vec![7u32; stride * 24];
        let rect = Rect::new(12, 6, 220, 12);
        let mut new = vec![7u32; rect.w as usize * rect.h as usize];
        for (x, y, val) in [(1, 1, 10), (150, 1, 20), (3, 10, 30), (218, 11, 40)] {
            new[y * rect.w as usize + x] = val;
        }
        let bands = changed_bands(&mirror, stride as u32, rect, &new);
        let sent_area: u64 = bands.iter().map(Rect::area).sum();
        assert!(sent_area < 32, "expected tight bands, got {bands:?}");
        for r in bands {
            for dy in 0..r.h {
                for dx in 0..r.w {
                    let lx = (r.x + dx) as usize;
                    let ly = (r.y + dy) as usize;
                    let nx = lx - rect.x as usize;
                    let ny = ly - rect.y as usize;
                    mirror[ly * stride + lx] = new[ny * rect.w as usize + nx];
                }
            }
        }
        for y in 0..rect.h as usize {
            let m = &mirror[(rect.y as usize + y) * stride + rect.x as usize..][..rect.w as usize];
            let n = &new[y * rect.w as usize..][..rect.w as usize];
            assert_eq!(m, n);
        }
    }
}
