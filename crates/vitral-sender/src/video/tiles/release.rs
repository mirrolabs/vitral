// SPDX-License-Identifier: AGPL-3.0-only
//! Tiles taken out of the video when the black box finds the video shown
//! over a picture that stood still for long (`screen::serve::watch`).
//!
//! A tile goes back to exact on its own once still ([`super::Tiles::follow`]);
//! one that the black box still finds under the video seconds later is
//! stuck, whatever kept it, and the device may show an old picture there.
//! Such a tile leaves the video at once, and the caller sends its exact
//! pixels in the frame that carries the mask without it. Tiles beside what
//! moves stay: the video shows there by design, the tile around what moves.
//!
//! A steady layer's tile ([`super::super::VideoSettings::steady`]) stays in
//! the video instead until its exact pixels are all below it: those still
//! to go go first, and the still band leaves at once when they went
//! ([`Tiles::leave_asked`]). Over a slow link a whole screen's refill takes
//! longer than the black box waits, and a tablet showed the old picture
//! below the video in a grid of tiles, then the new one in bands from the
//! top, for some 2 s after a scene change.

use std::time::Instant;

use vitral_proto::Rect;

use super::super::ReceiverVideo;
use super::{push, rows, Tiles};
use crate::motion::{intersection, TILE};

impl Tiles {
    /// Takes the tiles within `cell` (in the layer) that show the video away
    /// from what moves out of it at `now`, given `away` ([`Self::away`]).
    /// Returns the parts of `cell` they cover; and, for a steady layer, whose
    /// tiles stay until their exact pixels went, the parts of `cell` they
    /// cover, as their rows still to go where some are.
    pub(super) fn release(
        &mut self,
        cell: Rect,
        away: &[bool],
        now: Instant,
    ) -> (Vec<Rect>, Vec<Rect>) {
        let (mut left, mut queued) = (Vec::new(), Vec::new());
        for row in cell.y / TILE..(cell.y + cell.h).div_ceil(TILE).min(self.rows) {
            for column in cell.x / TILE..(cell.x + cell.w).div_ceil(TILE).min(self.columns) {
                let i = (row * self.columns + column) as usize;
                if !self.shown[i] || !away[i] {
                    continue;
                }
                if self.steady {
                    if self.stale[i] {
                        let height = self.size.1.saturating_sub(row * TILE).min(TILE);
                        self.stale[i] = false;
                        self.filling[i] = rows(0, height);
                        self.filling_since[i] = Some(now);
                    }
                    self.out[i] = true;
                    let tile = Rect::new(column * TILE, row * TILE, TILE, TILE);
                    let to_go = if self.filling[i] != 0 {
                        self.rows_to_go(i)
                    } else {
                        tile
                    };
                    push(&mut queued, to_go);
                    continue;
                }
                self.shown[i] = false;
                self.stale[i] = false;
                self.filling[i] = 0;
                self.filling_since[i] = None;
                self.left(i, now);
                let tile = Rect::new(column * TILE, row * TILE, TILE, TILE);
                left.extend(intersection(tile, cell));
            }
        }
        (left, queued)
    }

    /// The tiles the black box asked out of the video ([`Self::release`])
    /// leave it at `now`, a group of touching tiles at once, once the exact
    /// pixels of all of the group have gone below it: a still band of the
    /// screen goes back whole, not tile by tile.
    pub(super) fn leave_asked(&mut self, now: Instant) {
        if !self.out.contains(&true) {
            return;
        }
        let asked: Vec<bool> = (0..self.out.len())
            .map(|i| self.out[i] && self.shown[i])
            .collect();
        for group in self.components(&asked) {
            if group
                .iter()
                .all(|&i| !self.stale[i] && self.filling[i] == 0)
            {
                for i in group {
                    self.shown[i] = false;
                    self.out[i] = false;
                    self.left(i, now);
                }
            }
        }
    }
}

/// What the black box's request took out of the video.
#[derive(Debug, Default)]
pub struct Released {
    /// The areas of the screen that left the video, whose exact pixels must
    /// go now.
    pub left: Vec<Rect>,
    /// The areas of the screen of a steady layer's tiles that leave the
    /// video once all their exact pixels are below it: those still to go go
    /// first.
    pub queued: Vec<Rect>,
}

impl ReceiverVideo {
    /// Takes the tiles within `cells` (on the screen) that show the video
    /// away from what moves out of it at `now` ([`Released`]); empty if no
    /// tile left.
    pub fn release(&mut self, cells: &[Rect], now: Instant) -> Released {
        let mut released = Released::default();
        let Some(layer) = self.layer.as_mut().filter(|l| l.started && !l.hidden) else {
            return released;
        };
        let Some(tiles) = layer.tiles.as_mut() else {
            return released;
        };
        let (at, mut away) = (layer.area, tiles.away(now));
        // A steady layer's tiles kept in a playing video stay ([`super::hold`]).
        for (away, kept) in away.iter_mut().zip(tiles.kept(now)) {
            *away &= !kept;
        }
        let on_screen = |r: Rect| Rect::new(r.x + at.x, r.y + at.y, r.w, r.h);
        for &cell in cells {
            let Some(hit) = intersection(cell, at) else {
                continue;
            };
            let local = Rect::new(hit.x - at.x, hit.y - at.y, hit.w, hit.h);
            let (left, queued) = tiles.release(local, &away, now);
            released.left.extend(left.into_iter().map(on_screen));
            released.queued.extend(queued.into_iter().map(on_screen));
        }
        released
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_tile_stuck_in_the_video_leaves_it_but_not_one_beside_motion() {
        let now = Instant::now();
        // 10 by 5 tiles: (8, 2) moved long ago and is stuck in the video;
        // (3, 2) keeps moving, (2, 2) beside it.
        let mut t = Tiles::new(320, 160);
        t.moved(&[(8, 2)], now - Duration::from_secs(3));
        t.moved(&[(3, 2)], now);
        let (stuck, beside) = (2 * 10 + 8, 2 * 10 + 2);
        assert!(t.shown[stuck] && t.shown[beside]);
        let away = t.away(now);
        // A 64 px cell of the black box over each.
        let (left, _) = t.release(Rect::new(256, 64, 64, 64), &away, now);
        assert!(!left.is_empty() && !t.shown[stuck]);
        assert!(left.contains(&Rect::new(256, 64, 32, 32)), "{left:?}");
        assert!(t
            .release(Rect::new(64, 64, 64, 64), &away, now)
            .0
            .is_empty());
        assert!(t.shown[beside], "the tile beside what moves stays");
        // Its exact pixels go now, with the mask that leaves it out.
        assert_eq!(
            t.outside(Rect::new(256, 64, 32, 32)),
            vec![Rect::new(256, 64, 32, 32)]
        );
        assert_eq!(
            t.bits()[stuck / 8] & 1 << (stuck % 8),
            0,
            "the mask leaves it out"
        );
    }
}
