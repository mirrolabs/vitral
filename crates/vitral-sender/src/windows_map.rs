// SPDX-License-Identifier: AGPL-3.0-only
//! Which window each tile of the video layer shows, from the windows a
//! recorder lists in stacking order with each picture ([`crate::screen::moves::Seen`]).
//!
//! The screen is still recorded whole, so the system's own animations,
//! shadows, translucent backdrops and rounded corners stay exact. The list
//! only decides where the video may show ([`Aware`]):
//!
//! 1. A tile belongs to the topmost window that reaches it, if that window
//!    covers at least half of it; a tile that a window above covers less
//!    than half of is mixed, and never shows the video.
//! 2. Tiles enter the video only for a window whose content moves; the
//!    tiles around them enter only within the same window ([`Fence`]).
//! 3. A window that keeps playing gets no tiles around what moves, so the
//!    edges of a film stay put.
//! 4. For a moment after a window leaves the list, minimized or closed, its
//!    last place shows the video whatever is below it now, as the system
//!    still draws it there; a window that just entered the list shows its
//!    change however small.
//!
//! A sender turns this on with [`crate::screen::Serving::window_aware`],
//! only where its list is in stacking order and refreshed with the pictures.

use vitral_proto::Rect;

use crate::motion::TILE;
use crate::screen::WindowRect;

mod aware;
pub(crate) use aware::{Aware, Hook, Scene, Verdict};

/// The owner of a tile that no window owns: a window above covers less
/// than half of it, or it lies past the screen.
pub(crate) const MIXED: u32 = u32::MAX;

/// The owner of each tile of a grid, by index in a window list, topmost
/// first; the list's length for the desktop, which no window covers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Map {
    pub(crate) columns: u32,
    pub(crate) rows: u32,
    pub(crate) owner: Vec<u32>,
    /// How many tiles each owner has: one per window, then the desktop.
    pub(crate) owned: Vec<usize>,
}

impl Map {
    /// The owners of the tiles of `grid` (a layer's area on the screen,
    /// tiles of [`TILE`] from its top left) on a screen of `screen`, for
    /// `windows`, topmost first.
    ///
    /// Windows are painted from the bottom up, each over the tiles it
    /// reaches, so the topmost window that reaches a tile decides it. The
    /// cost is the windows' areas in tiles: some 10 000 steps for a
    /// desktop of a few dozen windows.
    pub(crate) fn new(windows: &[WindowRect], screen: (u32, u32), grid: Rect) -> Self {
        let (columns, rows) = (grid.w.div_ceil(TILE), grid.h.div_ceil(TILE));
        let desktop = u32::try_from(windows.len()).unwrap_or(MIXED - 1);
        let mut owner = vec![desktop; (columns * rows) as usize];
        let on_screen = |c: u32, r: u32| tile_on_screen(grid, (c, r), screen);
        for r in 0..rows {
            for c in 0..columns {
                if on_screen(c, r).is_none() {
                    owner[(r * columns + c) as usize] = MIXED;
                }
            }
        }
        for (index, w) in windows.iter().enumerate().rev() {
            let (x0, y0) = (i64::from(w.x), i64::from(w.y));
            let (x1, y1) = (x0 + i64::from(w.width), y0 + i64::from(w.height));
            let (gx, gy) = (i64::from(grid.x), i64::from(grid.y));
            let span = |lo: i64, hi: i64, origin: i64, count: u32| {
                let first = ((lo - origin).max(0) / i64::from(TILE)) as u32;
                let end = ((hi - origin).max(0) as u64).div_ceil(u64::from(TILE));
                first..(end.min(u64::from(count)) as u32)
            };
            for r in span(y0, y1, gy, rows) {
                for c in span(x0, x1, gx, columns) {
                    let Some(tile) = on_screen(c, r) else {
                        continue;
                    };
                    let covered = overlap(tile, (x0, y0, x1, y1));
                    if covered == 0 {
                        continue;
                    }
                    let i = (r * columns + c) as usize;
                    owner[i] = if covered * 2 >= tile.area() {
                        index as u32
                    } else {
                        MIXED
                    };
                }
            }
        }
        let mut owned = vec![0; windows.len() + 1];
        for &o in &owner {
            if let Some(n) = owned.get_mut(o as usize) {
                *n += 1;
            }
        }
        Self {
            columns,
            rows,
            owner,
            owned,
        }
    }

    /// The owner of the tile at (`column`, `row`); [`MIXED`] past the grid.
    pub(crate) fn at(&self, (column, row): (u32, u32)) -> u32 {
        if column >= self.columns || row >= self.rows {
            return MIXED;
        }
        self.owner[(row * self.columns + column) as usize]
    }
}

/// The part of tile (`column`, `row`) of `grid` on a screen of `screen`.
fn tile_on_screen(grid: Rect, (column, row): (u32, u32), (w, h): (u32, u32)) -> Option<Rect> {
    let x = grid.x.checked_add(column.checked_mul(TILE)?)?;
    let y = grid.y.checked_add(row.checked_mul(TILE)?)?;
    let (right, bottom) = (x.saturating_add(TILE).min(w), y.saturating_add(TILE).min(h));
    (x < right && y < bottom).then(|| Rect::new(x, y, right - x, bottom - y))
}

/// The pixels of `tile` within the rectangle from (`x0`, `y0`) to (`x1`, `y1`).
fn overlap(tile: Rect, (x0, y0, x1, y1): (i64, i64, i64, i64)) -> u64 {
    let w = (i64::from(tile.x + tile.w).min(x1) - i64::from(tile.x).max(x0)).max(0);
    let h = (i64::from(tile.y + tile.h).min(y1) - i64::from(tile.y).max(y0)).max(0);
    (w * h) as u64
}

/// Which tiles of a video layer may join each other: in one region of the
/// video, and as the tiles around what moves.
///
/// Empty, it lets every tile join any other, as without a window list.
#[derive(Debug, Clone, Default)]
pub(crate) struct Fence {
    owner: Vec<u32>,
    /// Whether the tiles around what moves may enter the video here.
    halo: Vec<bool>,
    /// Whether the tile is of a window that plays steadily, a film.
    plays: Vec<bool>,
}

impl Fence {
    /// A fence of each tile's `owner`, with the tiles around what moves let
    /// in where `halo` says, and no window that plays steadily.
    pub(crate) fn new(owner: Vec<u32>, halo: Vec<bool>) -> Self {
        Self {
            owner,
            halo,
            plays: Vec::new(),
        }
    }

    /// This fence, with the tiles of windows that play steadily as `plays`
    /// says.
    pub(crate) fn playing(mut self, plays: Vec<bool>) -> Self {
        self.plays = plays;
        self
    }

    /// Whether tile `i` is of a window that plays steadily; `None` without
    /// a fence, where no window list says which windows play.
    pub(crate) fn plays(&self, i: usize) -> Option<bool> {
        (!self.owner.is_empty()).then(|| self.plays.get(i).copied().unwrap_or(false))
    }

    /// True if the fence is empty or fences a grid of `count` tiles.
    pub(crate) fn fits(&self, count: usize) -> bool {
        self.owner.is_empty() || self.owner.len() == count
    }

    /// True if tiles `i` and `j` may be in one region of the video: both of
    /// the same window. Always true without a fence, or for a grid of
    /// another size than the fence's, as when a layer was just replaced.
    pub(crate) fn joins(&self, i: usize, j: usize) -> bool {
        match (self.owner.get(i), self.owner.get(j)) {
            (Some(&a), Some(&b)) => a == b && a != MIXED,
            _ => true,
        }
    }

    /// True if tile `j`, next to tile `i` that moved, may enter the video
    /// with it ([`Self::joins`]), and the window lets tiles around what
    /// moves in.
    pub(crate) fn halo(&self, i: usize, j: usize) -> bool {
        self.joins(i, j) && self.halo.get(j).is_none_or(|&h| h)
    }
}

#[cfg(test)]
mod tests;
