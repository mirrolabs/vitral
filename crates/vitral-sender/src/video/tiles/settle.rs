// SPDX-License-Identifier: AGPL-3.0-only
//! Still tiles going back to exact: their exact pixels go below the video,
//! unseen, and a region whose pixels are all there leaves the video at
//! once.
//!
//! A region leaves in the frame that carries the last of its exact pixels
//! ([`Tiles::leave_filled`], called once the frame's exact updates are
//! queued): the mask without it and those pixels reach the receiver in one
//! commit, so the receiver swaps the video's picture for the exact one in
//! one step, with no frame between them.

use std::time::{Duration, Instant};

use vitral_proto::Rect;

use vitral_engine::Engine;

use super::super::ReceiverVideo;
use super::{push, rows, Tiles, CARVE};
use crate::motion::TILE;
use crate::Result;

impl Tiles {
    /// Queues the exact pixels of the tiles still at `now`, smallest still
    /// region first, and takes out of the video the regions whose pixels
    /// are all below it.
    #[cfg(test)]
    pub(super) fn settle(&mut self, now: Instant) -> Vec<Rect> {
        self.settle_at(now, true)
    }

    /// [`Self::settle`], for a frame that carries a picture or exact pixels
    /// anyway (`piggyback`) or not. Returns the parts whose exact pixels go
    /// below the video now.
    pub(super) fn settle_at(&mut self, now: Instant, piggyback: bool) -> Vec<Rect> {
        let mut parts = self.requeue_stalled_refills(now);
        let (mut budget, held) = self.refill_budget(now, piggyback);
        let (away, kept) = (self.away(now), self.kept(now));
        let mut groups = self.groups(now, &away, &kept);
        groups.sort_by_key(Vec::len);
        let mut fill = |tiles: &mut Self, i: usize, budget: &mut u32| {
            if *budget > 0 && tiles.stale[i] && tiles.still(i, now) {
                *budget -= 1;
                tiles.stale[i] = false;
                let (column, row) = (i as u32 % tiles.columns, i as u32 / tiles.columns);
                tiles.filling[i] = rows(0, tiles.size.1.saturating_sub(row * TILE).min(TILE));
                tiles.filling_since[i] = Some(now);
                push(&mut parts, Rect::new(column * TILE, row * TILE, TILE, TILE));
            }
        };
        for group in &groups {
            for &i in group {
                fill(self, i, &mut budget);
            }
        }
        // The rest that stands still: away from what moves, ahead of its
        // turn to go back; near it too once the motion is no longer young,
        // to go back with its region.
        for i in 0..self.shown.len() {
            if self.shown[i] && !self.drag && (!held || away[i]) && !kept[i] {
                fill(self, i, &mut budget);
            }
        }
        self.leave(now, &groups);
        parts
    }

    /// Takes out of the video, at `now`, each of `groups` whose exact pixels
    /// are all below it, and the tiles the black box asked out
    /// ([`Self::leave_asked`]).
    fn leave(&mut self, now: Instant, groups: &[Vec<usize>]) {
        for group in groups {
            if group
                .iter()
                .all(|&i| !self.stale[i] && self.filling[i] == 0)
            {
                for &i in group {
                    self.shown[i] = false;
                    self.left(i, now);
                }
            }
        }
        self.leave_asked(now);
    }

    /// Takes out of the video, at `now`, the still regions whose exact
    /// pixels this frame's updates completed ([`Self::went`]). Called once
    /// the frame's exact updates are queued, so that the mask without those
    /// regions goes in the same commit as the last of their pixels.
    pub(super) fn leave_filled(&mut self, now: Instant) {
        if self.is_empty() {
            return;
        }
        let (away, kept) = (self.away(now), self.kept(now));
        let groups = self.groups(now, &away, &kept);
        self.leave(now, &groups);
    }

    /// True if tile `i` has stood still at `now` for as long as its kind of
    /// tile must to go back to exact ([`Self::settle_of`]).
    pub(super) fn still(&self, i: usize, now: Instant) -> bool {
        self.moved[i].is_none_or(|t| now.saturating_duration_since(t) >= self.settle_of(i))
    }

    /// What may go back to exact now, in groups that go each at once: a
    /// region of tiles that show the video ([`Self::regions`]) once all of
    /// it is still; and in a region where something still moves, the tiles
    /// still for [`CARVE`] and `away` from what moves, as a taskbar below a
    /// window that opens: the video stays only around what moves, and in
    /// what a steady layer `kept` ([`super::hold`]).
    pub(super) fn groups(&self, now: Instant, away: &[bool], kept: &[bool]) -> Vec<Vec<usize>> {
        let still_for = |at: Option<Instant>, d: Duration| {
            at.is_none_or(|t| now.saturating_duration_since(t) >= d)
        };
        let mut groups = Vec::new();
        for region in self.regions() {
            if region.iter().all(|&i| self.still(i, now)) {
                groups.push(region);
                continue;
            }
            // While a finger draws, what it left stays video until it
            // lifts or all of it stands still: what a selection drawn
            // covered went exactly while the finger still moved.
            if self.drag {
                continue;
            }
            let mut carved = vec![false; self.shown.len()];
            for &i in &region {
                carved[i] = still_for(self.moved[i], CARVE) && away[i] && !kept[i];
            }
            groups.extend(self.components(&carved));
        }
        groups
    }
}

impl ReceiverVideo {
    /// Takes out of the video, at `now`, the still regions whose exact
    /// pixels the frame's updates, queued by now, completed, and sends the
    /// mask without them: it goes in the same commit as those pixels.
    ///
    /// The mask only loses tiles here, so no picture has to follow it.
    pub fn leave_filled(&mut self, engine: &mut Engine, now: Instant) -> Result<()> {
        let id = self.place.layer;
        let Some(layer) = self.layer.as_mut().filter(|l| l.started && !l.hidden) else {
            return Ok(());
        };
        let Some(tiles) = layer.tiles.as_mut() else {
            return Ok(());
        };
        tiles.leave_filled(now);
        let bits = tiles.bits();
        if tiles.sent.as_ref().is_some_and(|sent| *sent != bits) {
            engine.video_mask(id, TILE as u16, bits.clone())?;
            tiles.sent = Some(bits);
        }
        Ok(())
    }
}
