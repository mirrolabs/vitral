// SPDX-License-Identifier: AGPL-3.0-only
//! Copying recorded pictures into the kept one, noting what changed.

use rayon::prelude::*;
use vitral_proto::Rect;

mod copy;
mod diff;
pub(super) use copy::{copy_area, copy_padded, copy_padded_masked};
use diff::{diff_and_copy_row, Bgra, FnPixel, RowPixel};

/// RGBA bytes as XRGB.
#[inline(always)]
pub fn rgba(p: &[u8]) -> u32 {
    let px = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
    ((px & 0xff) << 16) | (px & 0x0000_ff00) | ((px >> 16) & 0xff)
}

/// BGRA bytes (XRGB in little-endian memory) as XRGB.
#[inline(always)]
pub fn bgra(p: &[u8]) -> u32 {
    u32::from_le_bytes([p[0], p[1], p[2], p[3]]) & 0x00ff_ffff
}

/// True when a sample of the picture is almost all dark. About 160 pixels
/// are read, `pixels / 160` apart (at least one). A pixel is dark when each
/// of its first three bytes is below 16, whichever order those colour
/// channels are in. True when at least 24 pixels were read and at least 99 %
/// of them are dark. `stride` is the bytes between rows, or 0 when each row
/// is packed (`width * 4`). A slice too short to hold the picture is not
/// black: Windows Graphics Capture sometimes hands over a black frame as the
/// Start menu or a video starts, and only a frame that is really black
/// should be treated as one.
pub fn mostly_black(bytes: &[u8], width: usize, height: usize, stride: usize) -> bool {
    blank(bytes, width, height, stride) == Blank::Black
}

/// Whether a picture shows nothing: a display just made is blank, black or
/// of another single colour, until the system draws its desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blank {
    /// Almost all dark ([`mostly_black`]).
    Black,
    /// Almost all of one colour that is not dark, as an all-white picture.
    OneColour,
    /// A picture: more than one colour.
    No,
}

/// The most a colour channel may differ from the first pixel read for a
/// picture to be of one colour.
pub const SAME_COLOUR: u8 = 6;

/// How blank a sample of the picture is, read as [`mostly_black`] reads it.
///
/// [`Blank::OneColour`] when at least 24 pixels were read and at least 99 %
/// of them are within [`SAME_COLOUR`] of the first on each colour channel.
/// A slice too short to hold the picture is not blank.
pub fn blank(bytes: &[u8], width: usize, height: usize, stride: usize) -> Blank {
    let Some(pixels) = width.checked_mul(height).filter(|n| *n > 0) else {
        return Blank::No;
    };
    let Some(row) = width.checked_mul(4) else {
        return Blank::No;
    };
    let stride = if stride == 0 { row } else { stride };
    // The last pixel of the last row has to be in the slice.
    let Some(end) = height
        .checked_sub(1)
        .and_then(|y| y.checked_mul(stride))
        .and_then(|start| start.checked_add(row))
    else {
        return Blank::No;
    };
    if bytes.len() < end {
        return Blank::No;
    }
    let step = (pixels / 160).max(1);
    let (mut seen, mut dark, mut same) = (0u32, 0u32, 0u32);
    let mut first: Option<[u8; 3]> = None;
    let mut index = 0usize;
    while index < pixels {
        let (x, y) = (index % width, index / width);
        let Some(at) = y.checked_mul(stride).and_then(|row| row.checked_add(x * 4)) else {
            return Blank::No;
        };
        let Some(px) = bytes.get(at..at + 4) else {
            return Blank::No;
        };
        if px[0] < 16 && px[1] < 16 && px[2] < 16 {
            dark += 1;
        }
        let first = *first.get_or_insert([px[0], px[1], px[2]]);
        if (0..3).all(|c| px[c].abs_diff(first[c]) <= SAME_COLOUR) {
            same += 1;
        }
        seen += 1;
        index += step;
    }
    if seen < 24 {
        Blank::No
    } else if dark * 100 >= seen * 99 {
        Blank::Black
    } else if same * 100 >= seen * 99 {
        Blank::OneColour
    } else {
        Blank::No
    }
}

/// Minimum pixels in a screen before comparing rows in parallel.
const PARALLEL_PIXELS: usize = 128 * 1024;

/// Compares and updates one slice of rows `start_y..start_y + rows.len()`.
fn update_rows<P: RowPixel>(
    bytes: &[u8],
    (width, offset, stride): (usize, usize, usize),
    start_y: usize,
    screen_slice: &mut [u32],
    changed_slice: &mut [Option<(u32, u32)>],
    pixel: P,
) -> Option<(usize, usize, usize, usize)> {
    let mut rows: Option<(usize, usize)> = None;
    let mut columns = (width, 0usize);
    for (local_y, (to, slot)) in screen_slice
        .chunks_exact_mut(width)
        .zip(changed_slice.iter_mut())
        .enumerate()
    {
        let y = start_y + local_y;
        let from = &bytes[offset + y * stride..][..width * 4];
        let Some((first, last)) = diff_and_copy_row(to, from, pixel) else {
            continue;
        };
        *slot = Some((first as u32, last as u32));
        rows = Some((rows.map_or(y, |r| r.0), y));
        columns = (columns.0.min(first), columns.1.max(last));
    }
    rows.map(|(top, bottom)| (top, bottom, columns.0, columns.1))
}

/// Compares and updates a sub-rectangle slice of rows `row0..row0 + rows.len()`.
fn update_area_rows<P: RowPixel>(
    bytes: &[u8],
    (x, y, w, stride, width): (usize, usize, usize, usize, usize),
    row0: usize,
    screen_rows: &mut [u32],
    changed_slice: &mut [Option<(u32, u32)>],
    pixel: P,
) -> Option<(usize, usize, usize, usize)> {
    let mut bounds: Option<(usize, usize, usize, usize)> = None;
    for (local, (row_pixels, slot)) in screen_rows
        .chunks_exact_mut(width)
        .zip(changed_slice.iter_mut())
        .enumerate()
    {
        let row = row0 + local;
        let from = &bytes[row * stride..row * stride + w * 4];
        let to = &mut row_pixels[x..x + w];
        let Some((first, last)) = diff_and_copy_row(to, from, pixel) else {
            continue;
        };
        let (left, right, at) = (x + first, x + last, y + row);
        *slot = Some((left as u32, right as u32));
        bounds = Some(bounds.map_or((at, at, left, right), |b| {
            (b.0, at, b.2.min(left), b.3.max(right))
        }));
    }
    bounds
}

/// Like [`update_area`], specialized for little-endian `BGRA`/`BGRx` bytes
/// with wide SIMD comparisons and copies.
pub fn update_area_bgra(
    bytes: &[u8],
    (area, stride): (Rect, usize),
    width: usize,
    screen: &mut [u32],
    changed_rows: &mut Vec<Option<(u32, u32)>>,
) -> Option<Option<Rect>> {
    update_area_with(bytes, (area, stride), width, screen, changed_rows, Bgra)
}

/// Brings the part `area` of `screen` (the whole picture, row-major XRGB,
/// `width` pixels a row) up to date with the pixels of that part only, 4
/// bytes each in `bytes`, rows `stride` bytes apart (or packed if 0): for
/// a recorder told what changed, which reads and compares nothing else.
/// Returns the area that changed, if any, and notes in `changed_rows` the
/// first and last column that changed on each row of the screen. `None` if
/// `area` is not on the screen or `bytes` is too short.
pub fn update_area(
    bytes: &[u8],
    (area, stride): (Rect, usize),
    width: usize,
    screen: &mut [u32],
    changed_rows: &mut Vec<Option<(u32, u32)>>,
    pixel: impl Fn(&[u8]) -> u32 + Copy + Send + Sync,
) -> Option<Option<Rect>> {
    update_area_with(
        bytes,
        (area, stride),
        width,
        screen,
        changed_rows,
        FnPixel(pixel),
    )
}

fn update_area_with<P: RowPixel>(
    bytes: &[u8],
    (area, stride): (Rect, usize),
    width: usize,
    screen: &mut [u32],
    changed_rows: &mut Vec<Option<(u32, u32)>>,
    pixel: P,
) -> Option<Option<Rect>> {
    if width == 0 || screen.len() % width != 0 {
        return None;
    }
    let height = screen.len() / width;
    let (x, y, w, h) = (
        area.x as usize,
        area.y as usize,
        area.w as usize,
        area.h as usize,
    );
    if w == 0 || h == 0 || x + w > width || y + h > height {
        return None;
    }
    let stride = if stride == 0 { w * 4 } else { stride };
    bytes.get(..(h - 1) * stride + w * 4)?;
    changed_rows.clear();
    changed_rows.resize(height, None);
    let screen_band = &mut screen[y * width..(y + h) * width];
    let changed_band = &mut changed_rows[y..y + h];
    let workers = if w * h >= PARALLEL_PIXELS && h >= 4 {
        rayon::current_num_threads().min(h).min(8)
    } else {
        1
    };
    let bounds = if workers <= 1 {
        update_area_rows(
            bytes,
            (x, y, w, stride, width),
            0,
            screen_band,
            changed_band,
            pixel,
        )
    } else {
        let rows_per_worker = h.div_ceil(workers);
        screen_band
            .par_chunks_mut(rows_per_worker * width)
            .zip(changed_band.par_chunks_mut(rows_per_worker))
            .enumerate()
            .filter_map(|(i, (scr_chunk, chg_chunk))| {
                update_area_rows(
                    bytes,
                    (x, y, w, stride, width),
                    i * rows_per_worker,
                    scr_chunk,
                    chg_chunk,
                    pixel,
                )
            })
            .reduce_with(|a, b| (a.0.min(b.0), a.1.max(b.1), a.2.min(b.2), a.3.max(b.3)))
    };
    Some(bounds.map(|(top, bottom, left, right)| {
        Rect::new(
            left as u32,
            top as u32,
            (right - left + 1) as u32,
            (bottom - top + 1) as u32,
        )
    }))
}

/// Like [`update`], specialized for little-endian `BGRA`/`BGRx` bytes with
/// wide SIMD comparisons and copies.
pub fn update_bgra(
    bytes: &[u8],
    (width, offset, stride): (usize, usize, usize),
    screen: &mut [u32],
    changed_rows: &mut Vec<Option<(u32, u32)>>,
) -> Option<Option<Rect>> {
    update_with(bytes, (width, offset, stride), screen, changed_rows, Bgra)
}

/// Brings `screen`, the whole picture, row-major XRGB, up to date with a
/// picture of 4-byte pixels in `bytes` (`width` pixels a row, the first at
/// `offset`, rows `stride` bytes apart, or packed if 0); `pixel` turns four
/// bytes into XRGB. Returns the area that changed, if any, and notes in
/// `changed_rows` the first and last column that changed on each row.
/// `None` if `bytes` is too short.
pub fn update(
    bytes: &[u8],
    (width, offset, stride): (usize, usize, usize),
    screen: &mut [u32],
    changed_rows: &mut Vec<Option<(u32, u32)>>,
    pixel: impl Fn(&[u8]) -> u32 + Copy + Send + Sync,
) -> Option<Option<Rect>> {
    update_with(
        bytes,
        (width, offset, stride),
        screen,
        changed_rows,
        FnPixel(pixel),
    )
}

fn update_with<P: RowPixel>(
    bytes: &[u8],
    (width, offset, stride): (usize, usize, usize),
    screen: &mut [u32],
    changed_rows: &mut Vec<Option<(u32, u32)>>,
    pixel: P,
) -> Option<Option<Rect>> {
    if width == 0 || screen.len() % width != 0 {
        return None;
    }
    let height = screen.len() / width;
    let stride = if stride == 0 { width * 4 } else { stride };
    // Checked before anything is written.
    bytes.get(..offset + height.checked_sub(1)? * stride + width * 4)?;
    changed_rows.clear();
    changed_rows.resize(height, None);

    let workers = if screen.len() >= PARALLEL_PIXELS && height >= 4 {
        rayon::current_num_threads().min(height).min(8)
    } else {
        1
    };

    let bounds = if workers <= 1 {
        update_rows(
            bytes,
            (width, offset, stride),
            0,
            screen,
            changed_rows,
            pixel,
        )
    } else {
        // On the pool's threads, started once: a part of the rows each.
        let rows_per_worker = height.div_ceil(workers);
        screen
            .par_chunks_mut(rows_per_worker * width)
            .zip(changed_rows.par_chunks_mut(rows_per_worker))
            .enumerate()
            .filter_map(|(i, (scr_chunk, chg_chunk))| {
                update_rows(
                    bytes,
                    (width, offset, stride),
                    i * rows_per_worker,
                    scr_chunk,
                    chg_chunk,
                    pixel,
                )
            })
            .reduce_with(|a, b| (a.0.min(b.0), a.1.max(b.1), a.2.min(b.2), a.3.max(b.3)))
    };

    Some(bounds.map(|(top, bottom, left, right)| {
        Rect::new(
            left as u32,
            top as u32,
            (right - left + 1) as u32,
            (bottom - top + 1) as u32,
        )
    }))
}

#[cfg(test)]
mod tests;
