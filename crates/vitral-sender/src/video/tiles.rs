// SPDX-License-Identifier: AGPL-3.0-only
//! The video layer, shown only where something moves: the screen in
//! square tiles, the same as [`crate::motion`]'s, and a mask that names the
//! tiles where the receiver shows the video. The rest of the screen stays
//! exact below the layer and goes on being sent as it changes, so a menu
//! opened in a corner does not turn the whole screen into video. Once what
//! moved is still, its exact pixels go below the video, unseen, the smallest
//! still region first, and once all of a region's are there its tiles go
//! back to exact at once, in the frame that carries the last of them
//! ([`settle`]): no region swaps in bands. Regions apart go back each on its
//! own: a taskbar that stopped does not wait for a window that still moves.

use std::time::{Duration, Instant};

use vitral_engine::Engine;
use vitral_proto::Rect;

use super::ReceiverVideo;
use crate::motion::{intersection, without, TILE};
use crate::Result;
use join::push;
use recall::Recall;
use rows::rows;

/// The video features a screen's links announce for `codecs`: the codecs,
/// tile masks, and dynamic coded-resolution scaling.
pub fn link_caps(codecs: u32) -> u32 {
    if codecs == 0 {
        0
    } else {
        codecs | vitral_proto::caps::VIDEO_MASK | vitral_proto::caps::VIDEO_SCALE
    }
}

/// How long a tile where a film plays must stay still before it goes back
/// to exact ([`film`]): longer than the gap between two pictures of a film
/// at 10 pictures a second.
const SETTLE: Duration = Duration::from_millis(150);
/// How long any other tile must stay still before it goes back to exact:
/// four pictures at 60 a second. A window's animation ends once and for
/// all, and each further frame of waiting shows the video's softer picture
/// over a screen that stands still.
const SETTLE_QUICK: Duration = Duration::from_millis(66);
/// How long a tile must stay still to go back to exact while something else
/// in its region moves, apart from it: a taskbar below a window that opened,
/// or the static desktop around a restored video window.
const CARVE: Duration = Duration::from_millis(200);

/// The tiles of a video layer: which show the video, which have exact
/// pixels below them older than the screen, and when each last moved.
pub(super) struct Tiles {
    columns: u32,
    rows: u32,
    /// The width and height of the part of the layer on the screen: what
    /// lies past it, in a layer rounded up to the encoder's grid, never
    /// goes exactly.
    size: (u32, u32),
    shown: Vec<bool>,
    stale: Vec<bool>,
    /// For each tile, the rows of its exact pixels still to go below the
    /// video, a bit each, and when that refill was queued so stalled refills
    /// are re-queued instead of leaving video over still pixels.
    filling: Vec<u32>,
    filling_since: Vec<Option<Instant>>,
    moved: Vec<Option<Instant>>,
    /// When each tile itself actually changed (excluding the 1-tile halo),
    /// so `away` only shields 1 tile (32 px) around motion rather than 64 px.
    touched: Vec<Option<Instant>>,
    /// The mask the receiver was last sent, and when the latest picture
    /// looked at arrived.
    sent: Option<Vec<u8>>,
    seen: Option<Instant>,
    /// When exact pixels last went below the video, and since when some
    /// tile has kept moving.
    refilled: Option<Instant>,
    busy_since: Option<Instant>,
    /// A finger drags what does not scroll ([`crate::screen::Latest::dragging`]).
    drag: bool,
    /// The tiles that went back to exact lately ([`recall`]).
    recall: Recall,
    /// A stalled refill sends only its rows still to go
    /// (`Tiles::requeue_stalled_refills`, [`super::VideoSettings::steady`]).
    steady: bool,
    /// The tiles the black box asked out of the video that wait for their
    /// exact pixels to go below it first ([`release`]).
    out: Vec<bool>,
    /// Which tiles join in a region and around what moves ([`fence`]).
    fence: crate::windows_map::Fence,
    /// Whether a film plays in each tile, as of the last look ([`film`]).
    film: Vec<bool>,
}

impl Tiles {
    /// The tiles of a layer of `width` by `height`, none shown.
    pub(super) fn new(width: u32, height: u32) -> Self {
        let (columns, rows) = (width.div_ceil(TILE), height.div_ceil(TILE));
        let count = (columns * rows) as usize;
        Self {
            columns,
            rows,
            size: (width, height),
            shown: vec![false; count],
            stale: vec![false; count],
            filling: vec![0; count],
            filling_since: vec![None; count],
            moved: vec![None; count],
            touched: vec![None; count],
            sent: None,
            seen: None,
            refilled: None,
            busy_since: None,
            drag: false,
            recall: Recall::new(count),
            steady: false,
            out: vec![false; count],
            fence: Default::default(),
            film: vec![false; count],
        }
    }

    /// The tiles that show the video, in the layer.
    pub(super) fn shown_rects(&self) -> impl Iterator<Item = Rect> + '_ {
        let columns = self.columns;
        self.shown
            .iter()
            .enumerate()
            .filter(|(_, &s)| s)
            .map(move |(i, _)| {
                let i = i as u32;
                Rect::new((i % columns) * TILE, (i / columns) * TILE, TILE, TILE)
            })
    }

    /// True if no tile shows the video.
    pub(super) fn is_empty(&self) -> bool {
        !self.shown.contains(&true)
    }

    /// Active-tile mask descriptor for masked copies and NV12 skip-mask encoding.
    pub(super) fn active_tiles(&self) -> vitral_video::ActiveTiles<'_> {
        vitral_video::ActiveTiles {
            tile: TILE,
            columns: self.columns,
            rows: self.rows,
            shown: &self.shown,
        }
    }

    /// Number of tiles currently showing video, and total tiles in the layer.
    pub(super) fn tile_counts(&self) -> (usize, usize) {
        (self.shown.iter().filter(|&&s| s).count(), self.shown.len())
    }

    /// True if every tile intersecting `changed` (in output coordinates) is
    /// already active in `self.shown`.
    pub(super) fn covers_rect(&self, origin: Rect, changed: Rect) -> bool {
        let Some(hit) = intersection(origin, changed) else {
            return true;
        };
        let c0 = (hit.x - origin.x) / TILE;
        let c1 = (hit.x + hit.w - origin.x - 1) / TILE;
        let r0 = (hit.y - origin.y) / TILE;
        let r1 = (hit.y + hit.h - origin.y - 1) / TILE;
        for r in r0..=r1.min(self.rows.saturating_sub(1)) {
            for c in c0..=c1.min(self.columns.saturating_sub(1)) {
                if !self.shown[(r * self.columns + c) as usize] {
                    return false;
                }
            }
        }
        true
    }

    /// The tiles at (`column`, `row`) moved at `now`: they show the video,
    /// and so do those around them, which what moves reaches next, but
    /// those [`Self::held_exact`] or [`Self::still_beside`].
    fn moved(&mut self, changed: &[(u32, u32)], now: Instant) {
        for &(column, row) in changed {
            if column >= self.columns || row >= self.rows {
                continue;
            }
            for r in row.saturating_sub(1)..=(row + 1).min(self.rows - 1) {
                for c in column.saturating_sub(1)..=(column + 1).min(self.columns - 1) {
                    let i = (r * self.columns + c) as usize;
                    let beside = (c, r) != (column, row);
                    let fenced = !self.fence.halo((row * self.columns + column) as usize, i);
                    if beside && (self.held_exact(i, now) || self.still_beside(i, now) || fenced) {
                        continue;
                    }
                    if !self.shown[i] {
                        self.entered(i, now);
                    }
                    // What waited to go there exactly is held back: old.
                    self.stale[i] |= !self.shown[i] || self.filling[i] != 0;
                    self.shown[i] = true;
                    self.out[i] = false;
                    self.filling[i] = 0;
                    self.filling_since[i] = None;
                    self.moved[i] = Some(now);
                }
            }
            let i = (row * self.columns + column) as usize;
            self.stale[i] = true;
            self.touched[i] = Some(now);
        }
    }

    /// The parts of `area` (in the layer) to send exactly now: outside the
    /// tiles that show the video, or below those whose exact pixels go
    /// there in this frame. What changes under the others waits; which of
    /// them are old below is known from what moved ([`Self::moved`]), not
    /// from `area`: it is what waits to be sent, joined into one rectangle,
    /// and marking every tile in it old sent their exact pixels again and
    /// again, so that a screen where anything changed, a clock, a caret,
    /// never went back to exact.
    fn outside(&mut self, area: Rect) -> Vec<Rect> {
        let mut parts: Vec<Rect> = Vec::new();
        let rows = (area.y / TILE)..(area.y + area.h).div_ceil(TILE).min(self.rows);
        for row in rows {
            let mut run: Option<u32> = None;
            let columns = (area.x / TILE)..(area.x + area.w).div_ceil(TILE).min(self.columns);
            for column in columns.clone().chain([columns.end]) {
                let i = (row * self.columns + column) as usize;
                let shown = column < columns.end && self.shown[i] && self.filling[i] == 0;
                match (shown || column == columns.end, run) {
                    (true, Some(start)) => {
                        let tiles =
                            Rect::new(start * TILE, row * TILE, (column - start) * TILE, TILE);
                        if let Some(part) = intersection(tiles, area) {
                            push(&mut parts, part);
                            self.went(part);
                        }
                        run = None;
                    }
                    (false, None) => run = Some(column),
                    _ => {}
                }
            }
        }
        parts
    }

    /// The exact pixels of `part` (in the layer) go now: of the tiles it
    /// spans across, within the layer, the rows it covers have theirs.
    fn went(&mut self, part: Rect) {
        let layer = Rect::new(0, 0, self.size.0, self.size.1);
        for row in part.y / TILE..(part.y + part.h).div_ceil(TILE) {
            for column in part.x / TILE..(part.x + part.w).div_ceil(TILE) {
                let tile = Rect::new(column * TILE, row * TILE, TILE, TILE);
                let (Some(whole), Some(sent)) =
                    (intersection(tile, layer), intersection(tile, part))
                else {
                    continue;
                };
                if (sent.x, sent.w) == (whole.x, whole.w) {
                    let idx = (row * self.columns + column) as usize;
                    let went = rows(sent.y - tile.y, sent.h);
                    self.filling[idx] &= !went;
                    if self.filling[idx] == 0 {
                        self.filling_since[idx] = None;
                    }
                }
            }
        }
    }

    /// The mask: a bit for each tile, row by row, least significant first.
    fn bits(&self) -> Vec<u8> {
        let mut bits = vec![0u8; self.shown.len().div_ceil(8)];
        for (i, _) in self.shown.iter().enumerate().filter(|(_, &s)| s) {
            bits[i / 8] |= 1 << (i % 8);
        }
        bits
    }
}

impl ReceiverVideo {
    /// Follows what changed since the last look, for a receiver that takes
    /// masks: `touched_since` gives the tiles, on the grid of a layer that
    /// starts at a point of the screen, that pictures after an instant
    /// touched (every tile a change reaches, so that what changes
    /// together goes the same way, not part video and part exact in bands a
    /// picture apart), those of them kept out of the video
    /// (`crate::windows_map`), and the latest picture's instant. The tiles
    /// touched show the video, those still go back to exact, but while a
    /// finger `drag`s what does not scroll (`Tiles::follow`); those kept out
    /// that show it still get a new picture (`Tiles::withheld`). Sends the
    /// mask when it changed; returns the areas of the screen to send
    /// exactly.
    pub fn follow_tiles(
        &mut self,
        engine: &mut Engine,
        screen: (u32, u32),
        (has_unsent, drag): (bool, bool),
        touched_since: impl FnOnce(Option<Instant>, (u32, u32)) -> Touched,
        now: Instant,
    ) -> Result<Vec<Rect>> {
        let id = self.place.layer;
        let Some(layer) = &mut self.layer else {
            return Ok(Vec::new());
        };
        let Some(tiles) = &mut layer.tiles else {
            return Ok(Vec::new());
        };
        let first = tiles.seen.is_none();
        let (mut touched, withheld, eager, latest) =
            touched_since(tiles.seen, (layer.area.x, layer.area.y));
        tiles.animate(&eager);
        tiles.seen = latest;
        // Until the layer has seen a picture, what changed (the screen's
        // first picture, a new size) goes exactly: shown as video, the
        // whole screen showed the encoder's first, cold picture, black for
        // a moment on a phone that connected.
        if first {
            touched.clear();
        }
        let (x, y) = (layer.area.x, layer.area.y);
        tiles.size = (
            screen.0.saturating_sub(x).min(layer.area.w),
            screen.1.saturating_sub(y).min(layer.area.h),
        );
        let mut exact = Vec::new();
        (tiles.drag, tiles.steady) = (drag, self.steady);
        if layer.started && !layer.hidden {
            let moved;
            let renewed = !first && tiles.withheld(&withheld);
            (moved, exact) = tiles.follow(touched, now, layer.pending || has_unsent);
            layer.pending |= moved || renewed;
        } else {
            tiles.shown.fill(false);
            tiles.stale.fill(false);
            tiles.filling.fill(0);
            tiles.filling_since.fill(None);
        }
        let bits = tiles.bits();
        if tiles.sent.as_ref() != Some(&bits) {
            // Whenever the mask adds new tiles, force a full NV12 sync and a
            // fresh video frame so the expanded tiles never inherit stale pixels.
            let grew = tiles.sent.as_ref().is_none_or(|prev| {
                prev.len() != bits.len()
                    || bits.iter().zip(prev).any(|(&now, &was)| now & !was != 0)
            });
            if grew {
                layer.nv12_sync = true;
                layer.pending = true;
                if self.steady && layer.started {
                    let masks = (bits.as_slice(), tiles.sent.as_deref());
                    let total = tiles.shown.len();
                    layer.scene.look(masks, total, now, self.place.program);
                }
            }
            engine.video_mask(id, TILE as u16, bits.clone())?;
            tiles.sent = Some(bits);
        }
        Ok(exact
            .into_iter()
            .map(|r| Rect::new(r.x + x, r.y + y, r.w, r.h))
            .collect())
    }

    /// The whole screen went exactly: every tile has its exact pixels below.
    pub fn everything_went(&mut self) {
        if let Some(tiles) = self.layer.as_mut().and_then(|l| l.tiles.as_mut()) {
            tiles.filling.fill(0);
            tiles.filling_since.fill(None);
            tiles.stale.fill(false);
        }
    }

    /// How many tiles show the video now: none while the layer is hidden.
    pub fn shown_tiles(&self) -> usize {
        self.layer
            .as_ref()
            .filter(|l| l.started && !l.hidden)
            .and_then(|l| l.tiles.as_ref())
            .map_or(0, |t| t.shown.iter().filter(|&&s| s).count())
    }

    /// The parts of `area` (on the screen) that the layer leaves to the
    /// exact screen below it, if it shows only in its moving tiles.
    pub(super) fn outside_tiles(&mut self, area: Rect) -> Option<Vec<Rect>> {
        let layer = self.layer.as_mut()?;
        let tiles = layer.tiles.as_mut()?;
        let at = layer.area;
        let mut parts = without(area, at);
        if let Some(inside) = intersection(area, at) {
            let local = Rect::new(inside.x - at.x, inside.y - at.y, inside.w, inside.h);
            parts.extend(
                tiles
                    .outside(local)
                    .into_iter()
                    .map(|r| Rect::new(r.x + at.x, r.y + at.y, r.w, r.h)),
            );
        }
        Some(parts)
    }
}

mod fence;
mod film;
mod hold;
mod join;
mod late;
mod lost;
mod recall;
mod refill;
mod regions;
mod release;
pub use release::Released;
mod rows;
mod settle;
mod shows;
#[cfg(test)]
pub(super) mod sim;
#[cfg(test)]
mod slow;
#[cfg(test)]
mod tests;
mod unsent;
mod worth;
pub use worth::Touched;
