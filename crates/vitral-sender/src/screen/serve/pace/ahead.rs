// SPDX-License-Identifier: AGPL-3.0-only
//! What goes ahead of the bands of a large change ([`super::Pace`]): the
//! areas the watch found behind the screen ([`super::super::watch`]), and
//! small changes where the device shows the exact screen.
//!
//! A window minimized on a phone left its place to the video, and the
//! exact pixels of that place, a photograph of 2 million pixels, went
//! below the video in bands from the top for a second. The strip of the
//! taskbar and of the shadow above it changed meanwhile, outside the
//! video, and waited for the bands to reach it: the device showed the old
//! shadow for 0.8 to 1 s. What waits is one rectangle, so a strip joined
//! with the rows above it has no turn of its own.
//!
//! So the tiles the pictures touched since the last frame, where the video
//! does not show, go first in the next frame when they are few: up to
//! [`AHEAD_PIXELS`], whatever a pixel cost of late, since that cost is the
//! large change's, not theirs. A large change is more than that, and goes
//! in bands as before.

use std::time::Instant;

use vitral_proto::Rect;

use super::super::{Connected, Latest};
use super::{Pace, RESEND_LEFT};
use crate::motion::{intersection, TILE};

/// The most pixels that go ahead of the bands in one frame: a tablet's
/// width by 128 rows, which holds a phone's taskbar and the shadow above
/// it.
pub(super) const AHEAD_PIXELS: u32 = 2560 * 128;
/// The most areas of small changes that wait to go ahead: more are no
/// small change.
const AHEAD_LEFT: usize = 32;

/// What goes ahead of the bands.
#[derive(Default)]
pub(super) struct Ahead {
    /// What the watch found behind the screen.
    resend: Vec<Rect>,
    /// Small changes where the device shows the exact screen.
    small: Vec<Rect>,
    /// The latest picture whose tiles were looked at ([`look`]).
    seen: Option<Instant>,
}

/// Looks at the tiles the pictures of `latest` touched since the last
/// look: those the video of `c` does not show go ahead of the bands if
/// they are few ([`Pace::ahead`]).
///
/// On a screen that is `steady`, whose exact updates are bounded in bytes
/// while the video shows, the pace also learns where the video does not
/// show in what waits ([`Pace::seen`]).
pub(in super::super) fn look(c: &mut Connected, latest: &Latest, steady: bool) {
    let seen = (steady && c.video.showing())
        .then(|| c.pace.waiting(c.unsent, c.size))
        .flatten()
        .and_then(|area| c.video.seen_exactly(area));
    c.pace.seen(seen);
    let since = c.pace.ahead.seen;
    let (tiles, at) = latest.tiles_since(since, (0, 0));
    c.pace.ahead.seen = at;
    // A first look learns of pictures the device never lacked.
    let (Some(_), Some(size)) = (since, c.size) else {
        return;
    };
    let video = &c.video;
    c.pace
        .ahead(&tiles, |tile| video.shows_any_of(&[tile]), size);
}

/// The `tiles`, as (column, row) in rows then columns, that `shows` does
/// not name, on a screen of `size`: a rectangle for each run of them in a
/// row, joined with the same run in the row above.
fn areas(
    tiles: &[(u32, u32)],
    shows: impl Fn((u32, u32)) -> bool,
    (w, h): (u32, u32),
) -> Vec<Rect> {
    let screen = Rect::new(0, 0, w, h);
    let mut areas: Vec<Rect> = Vec::new();
    let mut last: Option<(u32, u32)> = None;
    for &(column, row) in tiles.iter().filter(|&&t| !shows(t)) {
        let tile = Rect::new(column * TILE, row * TILE, TILE, TILE);
        let Some(tile) = intersection(tile, screen) else {
            continue;
        };
        let beside = last == Some((column.wrapping_sub(1), row));
        last = Some((column, row));
        match areas.last_mut() {
            Some(run) if beside => run.w = tile.x + tile.w - run.x,
            _ => areas.push(tile),
        }
    }
    let mut joined: Vec<Rect> = Vec::new();
    for run in areas {
        let above = joined
            .iter_mut()
            .find(|a| (a.x, a.w, a.y + a.h) == (run.x, run.w, run.y));
        match above {
            Some(above) => above.h += run.h,
            None => joined.push(run),
        }
    }
    joined
}

impl Pace {
    /// Has `area`, found behind the screen, go first in the next frames.
    pub(in super::super) fn resend(&mut self, area: Rect) {
        let resend = &mut self.ahead.resend;
        resend.push(area);
        if resend.len() > RESEND_LEFT {
            let all = resend.iter().copied().reduce(Rect::union);
            *resend = all.into_iter().collect();
        }
    }

    /// Takes the `tiles` the pictures touched since the last frame, as
    /// (column, row) in rows then columns, on a screen of `size`: those
    /// `shows` does not name, where the device shows the exact screen, go
    /// first in the next frame if they are a small change, of
    /// [`AHEAD_PIXELS`] at most. While frames go whole, nothing goes ahead.
    pub(in super::super) fn ahead(
        &mut self,
        tiles: &[(u32, u32)],
        shows: impl Fn((u32, u32)) -> bool,
        size: (u32, u32),
    ) {
        if self.whole() {
            return;
        }
        let areas = areas(tiles, shows, size);
        let pixels: u64 = areas.iter().map(Rect::area).sum();
        let small = &mut self.ahead.small;
        if pixels > u64::from(AHEAD_PIXELS) || small.len() + areas.len() > AHEAD_LEFT {
            return;
        }
        small.extend(areas);
    }

    /// The areas found behind the screen, for a frame that goes whole.
    pub(super) fn take_resend(&mut self) -> Vec<Rect> {
        self.ahead.small.clear();
        std::mem::take(&mut self.ahead.resend)
    }

    /// Forgets what waits to go ahead: all that waits goes in one frame.
    pub(super) fn none_ahead(&mut self) {
        self.ahead.resend.clear();
        self.ahead.small.clear();
    }

    /// What goes ahead of the bands of `area`, all that waits, in a frame
    /// whose focus may take `share` pixels: the areas found behind, then
    /// the small changes, each from its top rows, within the larger of
    /// `share` and [`AHEAD_PIXELS`]; what does not fit waits for the next
    /// frames. Returns the areas and their pixels.
    pub(super) fn go_ahead(&mut self, area: Rect, share: u32) -> (Vec<Rect>, u32) {
        let most = share.max(AHEAD_PIXELS);
        let mut room = most;
        let mut first = Vec::new();
        let ahead = &mut self.ahead;
        for (list, at_most) in [
            (&mut ahead.resend, RESEND_LEFT),
            (&mut ahead.small, AHEAD_LEFT),
        ] {
            let waiting = std::mem::take(list);
            for part in waiting.into_iter().filter_map(|r| intersection(r, area)) {
                let rows = (room / part.w.max(1)).min(part.h);
                if rows == 0 {
                    list.push(part);
                    continue;
                }
                room -= part.w * rows;
                first.push(Rect::new(part.x, part.y, part.w, rows));
                if rows < part.h {
                    list.push(Rect::new(part.x, part.y + rows, part.w, part.h - rows));
                }
            }
            list.truncate(at_most);
        }
        (first, most - room)
    }
}

#[cfg(test)]
mod tests;
