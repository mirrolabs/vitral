// SPDX-License-Identifier: AGPL-3.0-only
//! Whether the video layer shows a change, and why not, for the log
//! (`crate::screen::serve`'s decision log).

use vitral_proto::Rect;

use super::super::ReceiverVideo;
use super::Tiles;
use crate::motion::{intersection, without, TILE};

impl Tiles {
    /// The parts of `area` (in the layer) where no tile shows the video,
    /// top rows first; `None` if no tile shows the video in `area`.
    ///
    /// Each part is a run of tiles in a row, joined with the same run in
    /// the rows above it.
    pub(in crate::video) fn seen(&self, area: Rect) -> Option<Vec<Rect>> {
        let mut parts: Vec<Rect> = Vec::new();
        let mut shows = false;
        let columns = (area.x / TILE)..(area.x + area.w).div_ceil(TILE).min(self.columns);
        for row in (area.y / TILE)..(area.y + area.h).div_ceil(TILE).min(self.rows) {
            let mut run: Option<u32> = None;
            for column in columns.clone().chain([columns.end]) {
                let shown =
                    column < columns.end && self.shown[(row * self.columns + column) as usize];
                shows |= shown;
                match (shown || column == columns.end, run.take()) {
                    (true, Some(start)) => {
                        let tiles =
                            Rect::new(start * TILE, row * TILE, (column - start) * TILE, TILE);
                        let Some(part) = intersection(tiles, area) else {
                            continue;
                        };
                        let above = parts
                            .iter_mut()
                            .find(|a| (a.x, a.w, a.y + a.h) == (part.x, part.w, part.y));
                        match above {
                            Some(above) => above.h += part.h,
                            None => parts.push(part),
                        }
                    }
                    (false, None) => run = Some(column),
                    (_, kept) => run = kept,
                }
            }
        }
        shows.then_some(parts)
    }
}

impl ReceiverVideo {
    /// The parts of `area` (on the screen) where the device shows the exact
    /// screen, top rows first, while the layer shows the video elsewhere in
    /// `area`; `None` if the layer shows no video in `area`.
    pub(crate) fn seen_exactly(&self, area: Rect) -> Option<Vec<Rect>> {
        let layer = self.layer.as_ref().filter(|l| l.started && !l.hidden)?;
        let at = layer.area;
        let inside = intersection(area, at)?;
        let Some(tiles) = layer.tiles.as_ref() else {
            return Some(without(area, at));
        };
        let local = Rect::new(inside.x - at.x, inside.y - at.y, inside.w, inside.h);
        let within = tiles.seen(local)?;
        let mut parts = without(area, at);
        parts.extend(
            within
                .into_iter()
                .map(|r| Rect::new(r.x + at.x, r.y + at.y, r.w, r.h)),
        );
        parts.sort_by_key(|r| (r.y, r.x));
        Some(parts)
    }

    /// True if the layer shows the video in any of `tiles` (columns and
    /// rows of its grid): in its tiles that show it, or anywhere for a
    /// layer without a mask.
    pub(crate) fn shows_any_of(&self, tiles: &[(u32, u32)]) -> bool {
        let Some(layer) = self.layer.as_ref().filter(|l| l.started && !l.hidden) else {
            return false;
        };
        let Some(t) = layer.tiles.as_ref() else {
            return !tiles.is_empty();
        };
        tiles
            .iter()
            .any(|&(c, r)| c < t.columns && r < t.rows && t.shown[(r * t.columns + c) as usize])
    }

    /// Why the layer shows nothing: it has not started, or it is hidden.
    /// Returns `None` while it shows.
    pub(crate) fn hidden_why(&self) -> Option<&'static str> {
        match &self.layer {
            None => Some("the video layer has not started"),
            Some(l) if !l.started => Some("the video layer waits for its first picture"),
            Some(l) if l.hidden => Some("hidden"),
            Some(_) => None,
        }
    }
}
