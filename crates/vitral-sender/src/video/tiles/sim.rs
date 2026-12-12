// SPDX-License-Identifier: AGPL-3.0-only
//! The tiles of a video layer as [`super::ReceiverVideo::follow_tiles`]
//! drives them, with no encoder: for the simulation of a screen served
//! frame by frame (`crate::screen::sim`).

use std::time::Instant;

use vitral_proto::Rect;

use super::Tiles;

/// A video layer's tiles over the whole screen, from its top left.
pub(crate) struct SimTiles(Tiles);

impl SimTiles {
    pub(crate) fn new(width: u32, height: u32) -> Self {
        Self(Tiles::new(width, height))
    }

    /// Whether the layer is steady (`VideoSettings::steady`), as
    /// `follow_tiles` sets it at each look.
    pub(crate) fn set_steady(&mut self, steady: bool) {
        self.0.steady = steady;
    }

    /// One look, as `follow_tiles` takes it: while the layer `shows`, the
    /// tiles `touched` that are worth it show the video and those still go
    /// back to exact; a hidden layer shows none. Returns whether tiles
    /// moved, and the parts to send exactly now.
    pub(crate) fn look(
        &mut self,
        touched: Vec<(u32, u32)>,
        now: Instant,
        (shows, pending, drag): (bool, bool, bool),
    ) -> (bool, Vec<Rect>) {
        let tiles = &mut self.0;
        tiles.drag = drag;
        if shows {
            return tiles.follow(touched, now, pending);
        }
        tiles.shown.fill(false);
        tiles.stale.fill(false);
        tiles.filling.fill(0);
        tiles.filling_since.fill(None);
        (false, Vec::new())
    }

    /// The parts of `area` the screen layer sends exactly.
    pub(crate) fn outside(&mut self, area: Rect) -> Vec<Rect> {
        self.0.outside(area)
    }

    /// The parts of `area` where no tile shows the video, if one does.
    pub(crate) fn seen(&self, area: Rect) -> Option<Vec<Rect>> {
        self.0.seen(area)
    }

    /// The exact pixels of `parts`, planned for a frame, did not go at
    /// `now` (`ReceiverVideo::unsent`).
    pub(crate) fn unsent(&mut self, parts: &[Rect], now: Instant) {
        for &part in parts {
            self.0.unsent(part, now);
        }
    }

    /// The still regions whose exact pixels all went leave the video at
    /// `now`, as `ReceiverVideo::leave_filled` has them once a frame's exact
    /// updates are queued.
    pub(crate) fn leave_filled(&mut self, now: Instant) {
        self.0.leave_filled(now);
    }

    /// Whether each tile shows the video, row by row.
    pub(crate) fn mask(&self) -> &[bool] {
        &self.0.shown
    }

    /// True if a layer shown only in these tiles may rest at `now`
    /// (`ReceiverVideo::rest`).
    pub(crate) fn rests(&self, now: Instant) -> bool {
        self.0.rests(now)
    }

    /// The layer showed again at `now`.
    pub(crate) fn woke(&mut self, now: Instant) {
        self.0.active_at(now);
    }

    /// Fences the tiles with `fence`, as `ReceiverVideo::fence` does.
    pub(crate) fn fence(&mut self, fence: crate::windows_map::Fence) {
        self.0.fence = if fence.fits(self.0.shown.len()) {
            fence
        } else {
            Default::default()
        };
    }

    /// How many tiles show the video.
    pub(crate) fn shown(&self) -> usize {
        self.0.tile_counts().0
    }
}
