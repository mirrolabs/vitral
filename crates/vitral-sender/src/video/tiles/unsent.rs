// SPDX-License-Identifier: AGPL-3.0-only
//! Exact rows planned for a frame that did not go: a frame of a steady
//! screen stops once its exact updates reach the bytes the link has room
//! for (`screen::serve::exact`), after the video's tiles were told they went
//! ([`Tiles::outside`]). The tiles that still show the video keep those rows
//! to go, so that none leaves the video before its exact pixels are below.

use std::time::Instant;

use vitral_proto::Rect;

use super::super::ReceiverVideo;
use super::{rows, Tiles};
use crate::motion::{intersection, TILE};

impl Tiles {
    /// The exact pixels of `part` (in the layer) did not go at `now`: of
    /// the tiles that show the video, the rows it covers are still to go.
    pub(super) fn unsent(&mut self, part: Rect, now: Instant) {
        let layer = Rect::new(0, 0, self.size.0, self.size.1);
        let Some(part) = intersection(part, layer) else {
            return;
        };
        for row in part.y / TILE..(part.y + part.h).div_ceil(TILE).min(self.rows) {
            for column in part.x / TILE..(part.x + part.w).div_ceil(TILE).min(self.columns) {
                let i = (row * self.columns + column) as usize;
                let tile = Rect::new(column * TILE, row * TILE, TILE, TILE);
                let Some(left) = intersection(tile, part) else {
                    continue;
                };
                if !self.shown[i] {
                    continue;
                }
                self.filling[i] |= rows(left.y - tile.y, left.h);
                self.filling_since[i].get_or_insert(now);
            }
        }
    }
}

impl ReceiverVideo {
    /// The exact pixels of `areas` (on the screen), planned for this frame
    /// ([`Self::outside`]), did not go: the tiles that show the video there
    /// stay in it until they do.
    pub fn unsent(&mut self, areas: &[Rect]) {
        let Some(layer) = self.layer.as_mut() else {
            return;
        };
        let at = layer.area;
        let Some(tiles) = layer.tiles.as_mut() else {
            return;
        };
        let now = Instant::now();
        for &area in areas {
            if let Some(inside) = intersection(area, at) {
                let local = Rect::new(inside.x - at.x, inside.y - at.y, inside.w, inside.h);
                tiles.unsent(local, now);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::SETTLE;
    use super::*;

    #[test]
    fn rows_that_did_not_go_keep_their_tiles_in_the_video() {
        let start = Instant::now();
        let mut t = Tiles::new(64, 32);
        t.moved(&[(0, 0), (1, 0)], start);
        let still = start + SETTLE + Duration::from_secs(1);
        let planned = t.settle(still);
        // Both tiles were planned and told they went; the second tile's
        // bottom half did not go.
        for &r in &planned {
            t.outside(r);
        }
        t.unsent(Rect::new(32, 16, 32, 16), still);
        assert!(t.settle(still).is_empty(), "nothing new to plan");
        assert!(!t.is_empty(), "the tiles wait for the rows still to go");
        // Those rows go: the tiles leave the video together.
        t.outside(Rect::new(32, 16, 32, 16));
        t.settle(still + Duration::from_millis(1));
        assert!(t.is_empty());
    }
}
