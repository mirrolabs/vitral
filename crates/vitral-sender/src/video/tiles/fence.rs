// SPDX-License-Identifier: AGPL-3.0-only
//! The video layer's tiles fenced by the windows they show
//! ([`crate::windows_map`]): the tiles around what moves enter the video
//! only within its window, regions of the video do not reach across
//! windows, and a window changed whole is a scene change.

use std::time::Instant;

use crate::windows_map::{Fence, Scene};

use super::super::ReceiverVideo;

impl ReceiverVideo {
    /// Fences the layer's tiles with `fence` for the next looks; an empty
    /// fence, or one of another grid, lets every tile join any other.
    pub(crate) fn fence(&mut self, fence: Fence) {
        if let Some(tiles) = self.layer.as_mut().and_then(|l| l.tiles.as_mut()) {
            tiles.fence = if fence.fits(tiles.shown.len()) {
                fence
            } else {
                Fence::default()
            };
        }
    }

    /// Has the next picture of a shown steady layer go as a key frame at
    /// `now` for `scene`, a window most of whose tiles entered the video at
    /// once, at most every [`super::super::steady::SCENE_EVERY`], and says so.
    ///
    /// The layer's own cut needs half of the screen to enter the video
    /// ([`super::super::steady::scene_change`]); a browser's tab switched in
    /// a smaller window kept blocks of the page left behind.
    pub(crate) fn window_scene(&mut self, scene: Scene, now: Instant, program: &str) {
        let steady = self.steady;
        let Some(layer) = self.layer.as_mut() else {
            return;
        };
        if !steady || !layer.started || layer.hidden || !layer.scene.ask(now) {
            return;
        }
        let a = scene.area;
        say!(
            program,
            "windows: a scene change in the window at {},{} ({}x{}): {} of its {} tiles \
             entered the video at once; its next picture is a key frame",
            a.x,
            a.y,
            a.w,
            a.h,
            scene.entered,
            scene.owned
        );
    }
}

#[cfg(test)]
mod tests;
