// SPDX-License-Identifier: AGPL-3.0-only
//! The exact updates of a frame, held on a steady screen within the bytes
//! the link has room for.
//!
//! The pace plans a frame's bands from what a pixel cost of late
//! ([`super::pace`]). A screen that turns from text, a few hundredths of a
//! byte a pixel, to a photograph or what a video showed, 2 to 4 bytes,
//! made the next frames megabytes: a phone's link held 6.3 MB in flight
//! against 591 KB allowed, its round trips rose from 4 ms to 285 ms, the
//! video was scaled down for the link and the pointer lagged. On a steady
//! screen ([`crate::video::VideoSettings::steady`]) the planned areas go in
//! small slices, and once the frame's exact updates reach
//! the bytes allowed ([`crate::ConnectedReceiver::exact_room`]), the rest
//! waits for the next frames, as what the pace did not plan does: the bytes
//! on the link, in flight and queued, stay within the budget, give or take
//! one slice.

use vitral_proto::Rect;

use super::super::latest::{Changed, Latest};
use super::fresh::Fresh;
use super::{first, start_output, Connected, SCREEN_LAYER};
use crate::Result;

/// The rows and the columns of one slice: at most 32 KB of pixels that no
/// encoding packs, some 24 KB of a photograph, which is what a frame may
/// carry beyond its room. Slices start at multiples of [`SLICE_COLUMNS`] on
/// the screen, so that they keep the video's tiles whole across their width.
const SLICE_ROWS: u32 = 16;
const SLICE_COLUMNS: u32 = 512;

/// What went of a frame's exact updates.
pub(super) struct Sent {
    /// The pixels read and compared.
    pub(super) pixels: u64,
    /// What waits for the next frames.
    pub(super) left: Changed,
    /// The engine copied content that scrolled in what changed since the
    /// last frame ([`super::fresh`]).
    pub(super) scrolled: bool,
}

/// Sends `parts` (`None` for the whole screen) as exact updates of `c`'s
/// screen layer, read from `latest`; with `room`, those of a steady screen,
/// within about `room` bytes (in tile-aligned `16x512` slices while `film`
/// shows video, or full-width `16`-row bands when `!film` to avoid mid-row
/// cutouts); a scroll copy the engine finds counts only in what is `fresh`.
/// Returns `None` when `latest` has no picture yet.
pub(super) fn send(
    c: &mut Connected,
    latest: &Latest,
    parts: impl IntoIterator<Item = Option<Rect>>,
    (room, film, fresh): (Option<usize>, bool, &Fresh),
    sends_cursor: bool,
) -> Result<Option<Sent>> {
    let start = c.receiver.engine.queued_bytes();
    let (mut pixels, mut scrolled) = (0, false);
    let slices = parts.into_iter().flat_map(|area| match (room, area) {
        (Some(_), Some(area)) if film => slices(area).into_iter().map(Some).collect(),
        (Some(_), Some(area)) => row_slices(area).into_iter().map(Some).collect(),
        _ => vec![area],
    });
    let mut picture = true;
    let left = within(slices, room, |area| {
        let Some((width, height, area)) = latest.read(area, &mut c.scratch) else {
            picture = false;
            return Ok(None);
        };
        start_output(c, (width, height), sends_cursor)?;
        let layer = c.receiver.layer(SCREEN_LAYER);
        let engine = &mut c.receiver.engine;
        c.first.pixels_sent |= engine.update_layer(layer, area, &c.scratch)?.is_some();
        scrolled |= engine.take_scrolled() && fresh.reaches(area);
        pixels += area.area();
        Ok(Some(engine.queued_bytes().saturating_sub(start)))
    })?;
    if !picture {
        first::none_yet(c);
        return Ok(None);
    }
    if !left.is_empty() {
        c.video.unsent(&left);
    }
    let left = left
        .into_iter()
        .reduce(Rect::union)
        .map_or(Changed::Nothing, Changed::Area);
    Ok(Some(Sent {
        pixels,
        left,
        scrolled,
    }))
}

/// `area` in full-width horizontal strips of [`SLICE_ROWS`] at most: used when
/// no video covers the screen so byte-limited frames never stop mid-row with a
/// 512 px rectangular cutout.
fn row_slices(area: Rect) -> Vec<Rect> {
    let bottom = area.y + area.h;
    (area.y..bottom)
        .step_by(SLICE_ROWS as usize)
        .map(|y| Rect::new(area.x, y, area.w, SLICE_ROWS.min(bottom - y)))
        .collect()
}

/// `area` in slices of [`SLICE_ROWS`] by [`SLICE_COLUMNS`] at most, row by
/// row from the top.
fn slices(area: Rect) -> Vec<Rect> {
    let (right, bottom) = (area.x + area.w, area.y + area.h);
    let mut slices = Vec::new();
    for y in (area.y..bottom).step_by(SLICE_ROWS as usize) {
        let h = SLICE_ROWS.min(bottom - y);
        let mut x = area.x;
        while x < right {
            let end = ((x / SLICE_COLUMNS + 1) * SLICE_COLUMNS).min(right);
            slices.push(Rect::new(x, y, end - x, h));
            x = end;
        }
    }
    slices
}

/// Sends each of `areas` through `send`, which returns the bytes the frame
/// queued so far, until they reach `room`; with no `room`, all of them.
/// Returns the areas that wait, or stops early, with what it gave, when
/// `send` returns `None`.
fn within(
    areas: impl IntoIterator<Item = Option<Rect>>,
    room: Option<usize>,
    mut send: impl FnMut(Option<Rect>) -> Result<Option<usize>>,
) -> Result<Vec<Rect>> {
    let (mut queued, mut left) = (0, Vec::new());
    for area in areas {
        if let (Some(room), Some(area)) = (room, area) {
            if queued >= room {
                left.push(area);
                continue;
            }
        }
        match send(area)? {
            Some(now) => queued = now,
            None => return Ok(left),
        }
    }
    Ok(left)
}

#[cfg(test)]
mod tests;
