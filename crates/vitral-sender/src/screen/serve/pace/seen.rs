// SPDX-License-Identifier: AGPL-3.0-only
//! What the device shows exactly goes before what refills below the video
//! ([`super::Pace`]).
//!
//! A window minimized on a tablet lost its shadow in the picture in which
//! it began to shrink, a change too large to go ahead of the bands
//! ([`super::ahead`]). Its place then went as video, and the exact pixels
//! of the desktop it uncovered, a photograph, went below the video in
//! bands from the top, within the bytes the link had room for. The rows
//! of the shadow, below the video, waited behind them: the device showed
//! the old shadow as a dark band above the taskbar for 1.2 s.
//!
//! A refill below the video is not seen until its tiles leave the video;
//! a row where no video shows is seen as long as it is behind. So, while
//! the video shows in what waits and a frame's exact updates are bounded in
//! bytes (`super::super::exact`), the parts of what waits where no video
//! shows go first in each frame, up to [`SEEN_PIXELS`]: what did not change
//! there costs no byte. Where the bytes ran out, the next frame starts, so
//! that every such row has its turn however much changed above it.

use vitral_proto::Rect;

use super::Pace;
use crate::motion::intersection;

/// The most pixels seen exactly that go first in one frame: a tablet's
/// width by 512 rows, which a frame reads and compares in about a
/// millisecond.
pub(super) const SEEN_PIXELS: u32 = 2560 * 512;

/// The parts of what waits that the device shows exactly, and whose turn
/// is next.
#[derive(Default)]
pub(super) struct Seen {
    /// Where no video shows in what waits, top rows first, for this frame.
    parts: Vec<Rect>,
    /// The row the next frame starts at; the top if `None`.
    from: Option<u32>,
    /// What this frame took, in order, and the pixels that go before it.
    planned: Vec<Rect>,
    before: u64,
}

/// `parts` in the order they go from row `from`: what lies at or below
/// that row, then what lies above it.
fn turned(parts: &[Rect], from: u32) -> Vec<Rect> {
    let (mut below, mut above) = (Vec::new(), Vec::new());
    for &part in parts {
        let bottom = part.y + part.h;
        if bottom <= from {
            above.push(part);
        } else if part.y >= from {
            below.push(part);
        } else {
            below.push(Rect::new(part.x, from, part.w, bottom - from));
            above.push(Rect::new(part.x, part.y, part.w, from - part.y));
        }
    }
    below.extend(above);
    below
}

impl Pace {
    /// Tells the pace where no video shows in what waits, top rows first,
    /// for the next frame; `None` while no video shows there or the
    /// frame's exact updates are not bounded in bytes.
    pub(in super::super) fn seen(&mut self, parts: Option<Vec<Rect>>) {
        self.seen.parts = parts.unwrap_or_default();
        if self.seen.parts.is_empty() {
            self.seen.from = None;
        }
    }

    /// Forgets what the device shows exactly: all that waits goes in one
    /// frame.
    pub(super) fn none_seen(&mut self) {
        self.seen = Seen::default();
    }

    /// The parts of `area`, all that waits, that the device shows exactly
    /// and that go first in this frame, after `before` pixels: from the row
    /// whose turn it is, up to [`SEEN_PIXELS`].
    pub(super) fn seen_first(&mut self, area: Option<Rect>, before: u64) -> Vec<Rect> {
        let seen = &mut self.seen;
        seen.planned.clear();
        seen.before = before;
        let Some(area) = area else {
            return Vec::new();
        };
        let parts: Vec<Rect> = seen
            .parts
            .iter()
            .filter_map(|&r| intersection(r, area))
            .collect();
        let mut room = SEEN_PIXELS;
        let mut next = None;
        for part in turned(&parts, seen.from.unwrap_or(0)) {
            let rows = (room / part.w.max(1)).min(part.h);
            if rows < part.h {
                next = Some(part.y + rows);
            }
            if rows == 0 {
                break;
            }
            room -= part.w * rows;
            seen.planned.push(Rect::new(part.x, part.y, part.w, rows));
            if next.is_some() {
                break;
            }
        }
        seen.from = next;
        seen.planned.clone()
    }

    /// The frame's exact updates read `pixels` pixels in the order planned,
    /// and stopped there if not `all` of them went: the next frame starts
    /// at the first row seen exactly that did not go.
    pub(in super::super) fn went(&mut self, pixels: u64, all: bool) {
        let seen = &mut self.seen;
        if all {
            return;
        }
        let mut left = pixels.saturating_sub(seen.before);
        for part in &seen.planned {
            if left < part.area() {
                let rows = (left / u64::from(part.w.max(1))) as u32;
                seen.from = Some(part.y + rows);
                return;
            }
            left -= part.area();
        }
    }
}

#[cfg(test)]
mod tests;
