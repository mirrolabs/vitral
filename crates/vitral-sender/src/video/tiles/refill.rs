// SPDX-License-Identifier: AGPL-3.0-only
//! The pace at which the exact pixels of still tiles go below the video
//! while something else moves, and which tiles are away from what moves.

use std::time::{Duration, Instant};

use vitral_proto::Rect;

use super::{push, Tiles};
use crate::motion::TILE;

/// How long the exact pixels of all the layer's tiles take at least to go
/// below the video: what a large motion leaves behind goes over a few
/// frames, unseen below the video, rather than in one. What a frame sends
/// is also held within the link's rate ([`crate::rate`]), which a sender
/// once lacked: a whole screen then went in a quarter of a second at 120
/// frames a second, some 40 Mbit/s, and the next menu waited behind it. At
/// 1.5 s, the video's softer picture showed for some 2 s over a phone's
/// whole screen that stood still, and over what a dragged window left.
const REFILL: Duration = Duration::from_millis(500);
/// The most time one frame's share of [`REFILL`] counts.
pub(super) const REFILL_STEP: Duration = Duration::from_millis(100);
/// While something moves, the exact pixels go below the video at
/// [`HOLD_SHARE`] of their pace, and none near what moves, so that what
/// moves has most of the link: a photo's 6 MB going while a menu opened
/// made it jerk. Motion longer than this, a film, lets them go at their
/// pace.
const MOVING_HOLDS: Duration = Duration::from_millis(500);
/// The share of their pace at which exact pixels go below the video while
/// motion holds them: fast enough that a full-screen window restore around
/// a playing video clears its surrounding static tiles within ~0.6 s while
/// still leaving headroom for the active motion.
const HOLD_SHARE: f64 = 0.60;
/// The fewest tiles a frame while motion holds them: a few kilobytes,
/// unfelt.
const HOLD_LEAST: u32 = 4;
/// Minimum spacing between refill batches while the screen has active
/// motion and a real capture frame is already being committed: below one 60 Hz
/// interval so real capture frames piggyback refills directly.
const MOVING_REFILL_INTERVAL: Duration = Duration::from_millis(14);
/// Minimum spacing for standalone refill commits (when no new video or exact
/// screen pixels are pending on this wakeup) while motion is still active:
/// long enough that receiver ACK wakeups between 25–60 fps captures (~18–35 ms)
/// let the next capture frame piggyback the refill instead of emitting extra
/// sub-frame commits, while still advancing refills if motion slows or pauses.
const IDLE_REFILL_INTERVAL: Duration = Duration::from_millis(50);
/// Maximum time a tile may remain mid-refill (`filling[i] != 0`) before being
/// re-marked stale and queued again, preventing clipped, split, or starved
/// exact updates from trapping a tile group in video indefinitely.
pub(super) const REFILL_RETRY: Duration = Duration::from_millis(250);

impl Tiles {
    /// Re-marks any tile whose exact refill has not completed within
    /// [`REFILL_RETRY`] so the next settle pass queues its exact pixels again.
    ///
    /// Over a slow link, a whole screen's refill waits in bands for longer
    /// than that, and the rows of a tile already sent went again, some 10 %
    /// more of the screen. A steady layer's tile ([`Tiles::steady`]) sends
    /// again only the rows still to go, returned here, at once.
    pub(super) fn requeue_stalled_refills(&mut self, now: Instant) -> Vec<Rect> {
        let mut again = Vec::new();
        for i in 0..self.filling.len() {
            if self.filling[i] != 0
                && self.filling_since[i]
                    .is_some_and(|at| now.saturating_duration_since(at) >= REFILL_RETRY)
            {
                if self.steady {
                    push(&mut again, self.rows_to_go(i));
                    self.filling_since[i] = Some(now);
                    continue;
                }
                self.filling[i] = 0;
                self.filling_since[i] = None;
                self.stale[i] = true;
            }
        }
        again
    }

    /// The rows of tile `i` (in the layer) whose exact pixels are still to
    /// go below the video, from the first to the last of them.
    pub(super) fn rows_to_go(&self, i: usize) -> Rect {
        let rows = self.filling[i];
        let (from, to) = (rows.trailing_zeros(), 32 - rows.leading_zeros());
        let (column, row) = (i as u32 % self.columns, i as u32 / self.columns);
        Rect::new(
            column * TILE,
            row * TILE + from.min(to),
            TILE,
            to.saturating_sub(from),
        )
    }

    /// How many tiles' exact pixels may go below the video at `now`, and
    /// whether motion holds them back.
    ///
    /// While nothing moves, all of them: a region that stood still waited
    /// for its share of [`REFILL`] frame after frame, 0.5 to 2 s for a
    /// phone's screen, under the video's last picture. While something
    /// moves, their share of [`REFILL`] for the time since the last that
    /// went, one at least; and while that motion is young, [`HOLD_SHARE`]
    /// of that pace, and only away from what moves.
    ///
    /// While something is still moving, wakeups closer than
    /// [`MOVING_REFILL_INTERVAL`] (when `piggyback` is true, i.e., a capture
    /// frame is already being sent) or [`IDLE_REFILL_INTERVAL`] (when no
    /// capture or exact update is pending) return a budget of `0` without
    /// advancing `refilled`, letting the next capture frame carry the
    /// accumulated refill budget in the same commit.
    pub(super) fn refill_budget(&mut self, now: Instant, piggyback: bool) -> (u32, bool) {
        let moving = (0..self.moved.len()).any(|i| !self.still(i, now));
        self.busy_since = if moving {
            Some(self.busy_since.unwrap_or(now))
        } else {
            None
        };
        let held = self
            .busy_since
            .is_some_and(|since| now.saturating_duration_since(since) < MOVING_HOLDS);
        let spacing = if piggyback {
            MOVING_REFILL_INTERVAL
        } else {
            IDLE_REFILL_INTERVAL
        };
        if moving
            && self
                .refilled
                .is_some_and(|at| now.saturating_duration_since(at) < spacing)
        {
            return (0, held);
        }
        // Nothing moves: what stands still goes at once, held only by what
        // the frame may carry (`crate::screen::serve`'s pace and room).
        if !moving {
            self.refilled = Some(now);
            return (u32::MAX, false);
        }
        let since = self
            .refilled
            .map_or(REFILL_STEP, |at| now.saturating_duration_since(at))
            .min(REFILL_STEP);
        self.refilled = Some(now);
        let tiles = f64::from(self.columns * self.rows);
        let paced = tiles * since.as_secs_f64() / REFILL.as_secs_f64();
        if held {
            return (((paced * HOLD_SHARE) as u32).max(HOLD_LEAST), true);
        }
        ((paced as u32).max(1), false)
    }

    /// For each tile, whether it is away from what moves at `now`: neither
    /// it nor a tile next to it actually changed within the time a tile
    /// must stay still ([`Tiles::settle_of`]). Checking
    /// `touched` (rather than the halo-expanded `moved`) prevents a 64 px
    /// double halo around playing video from staying stuck in video forever.
    pub(super) fn away(&self, now: Instant) -> Vec<bool> {
        let (columns, rows) = (self.columns as usize, self.rows as usize);
        let moving: Vec<bool> = (0..self.touched.len())
            .map(|i| {
                self.touched[i]
                    .is_some_and(|t| now.saturating_duration_since(t) < self.settle_of(i))
            })
            .collect();
        (0..moving.len())
            .map(|i| {
                let (c, r) = (i % columns, i / columns);
                !(r.saturating_sub(1)..=(r + 1).min(rows - 1)).any(|nr| {
                    (c.saturating_sub(1)..=(c + 1).min(columns - 1))
                        .any(|nc| moving[nr * columns + nc])
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::SETTLE;
    use super::*;

    #[test]
    fn stalled_or_partially_clipped_refill_requeues_and_clears_video_ghost() {
        let start = Instant::now();
        let mut t = Tiles::new(64, 32);
        t.moved(&[(0, 0)], start);
        let t1 = start + SETTLE;
        // Nothing else moves: both tiles are queued at once.
        assert_eq!(t.settle(t1), vec![Rect::new(0, 0, 64, 32)]);
        // Simulate a partial-width slice that did not cover all 32 columns of
        // tile (0, 0), leaving its refill incomplete as if dropped/clipped.
        t.outside(Rect::new(0, 0, 16, 32));
        t.outside(Rect::new(32, 0, 32, 32));
        assert!(t.settle(t1 + Duration::from_millis(50)).is_empty());
        assert!(
            !t.is_empty(),
            "group waits until all tiles finish refilling"
        );

        // After REFILL_RETRY, the stuck tile is automatically re-queued so
        // the video overlay clears back to crisp exact pixels instead of
        // lingering forever as a ghost.
        let t2 = t1 + REFILL_RETRY;
        let retry = t.settle(t2);
        assert_eq!(retry, vec![Rect::new(0, 0, 32, 32)]);
        for r in retry {
            t.outside(r);
        }
        t.settle(t2 + Duration::from_millis(5));
        assert!(
            t.is_empty(),
            "video ghost must clear once retried refill goes"
        );
    }
}
