// SPDX-License-Identifier: AGPL-3.0-only
//! A look that comes after pictures were forgotten.
//!
//! The tiles a picture changed are kept for a second
//! (`crate::screen::touched`). A receiver whose link stalled for longer
//! looks again without learning all that changed meanwhile: a tile that
//! shows the video could then go back to exact over pixels older than the
//! screen, never marked old. After such a gap every tile that shows the
//! video is old, below it and in its last picture.

use std::time::Instant;

use super::super::ReceiverVideo;
use super::Tiles;

impl Tiles {
    /// Every tile that shows the video is old below it, and any exact
    /// pixels on their way there are to go again.
    fn all_old(&mut self) {
        for i in 0..self.shown.len() {
            if self.shown[i] {
                self.stale[i] = true;
                self.filling[i] = 0;
                self.filling_since[i] = None;
            }
        }
    }
}

impl ReceiverVideo {
    /// Marks every tile that shows the video old if `lost` says that
    /// pictures since the layer's last look, whose instant it is given,
    /// were forgotten; the layer's next picture then shows them as they
    /// are now.
    pub fn lost_looks(&mut self, lost: impl FnOnce(Option<Instant>) -> bool) {
        let Some(layer) = self.layer.as_mut() else {
            return;
        };
        let Some(tiles) = layer.tiles.as_mut() else {
            return;
        };
        if tiles.is_empty() || !lost(tiles.seen) {
            return;
        }
        tiles.all_old();
        layer.pending = true;
        layer.nv12_sync = true;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use vitral_proto::Rect;

    use super::*;

    #[test]
    fn after_a_gap_no_tile_goes_back_over_pixels_that_were_not_sent_again() {
        let start = Instant::now();
        let mut t = Tiles::new(128, 64);
        t.moved(&[(1, 0)], start);
        // Still: its exact pixels are planned, and some went.
        let later = start + Duration::from_millis(200);
        let planned = t.settle(later);
        assert!(!planned.is_empty());
        t.outside(Rect::new(0, 0, 128, 16));
        // Pictures were forgotten meanwhile: all of it is old again.
        t.all_old();
        t.leave_filled(later);
        assert!(!t.is_empty(), "no tile left over pixels that may be old");
        assert!((0..8).all(|i| !t.shown[i] || t.stale[i] && t.filling[i] == 0));
        // Its exact pixels go again, whole, and only then it leaves.
        let again = t.settle(later + Duration::from_millis(1));
        assert!(!again.is_empty());
        for r in again {
            t.outside(r);
        }
        t.leave_filled(later + Duration::from_millis(2));
        assert!(t.is_empty());
    }
}
