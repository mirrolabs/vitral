// SPDX-License-Identifier: AGPL-3.0-only
//! Whole frames, for a receiver whose video cannot carry what moves: the
//! sender has no encoder that starts, or the receiver decodes none of its
//! codecs.
//!
//! Bands of a change that goes on, a page scrolled, show the picture in
//! pieces of different moments: a phone showed a scrolled page as a grid of
//! tiles that flickered, and the bands' turns, which favour where the hand
//! is, left other rows old for seconds. Each frame here takes all that
//! waits instead. The receiver composes an output only on its `Commit`
//! (spec §1), so it shows each picture whole. The frame rate falls to what
//! the link carries: a large frame waits until the one before it is
//! acknowledged ([`Pace::paced`]), and the link's rate is measured on each
//! (`crate::rate`).
//!
//! A frame takes at most what the link carries in [`WITHIN`]: a larger one
//! would hold the link for seconds, and a receiver that stays silent for
//! [`crate::SILENT`] is let go. A change larger than that goes in sweeps,
//! a band of that size a frame from its top row down; what changes
//! meanwhile waits for the next sweep, so that no row waits for more than
//! two sweeps.

use std::time::Duration;

use vitral_proto::Rect;

use super::{band_rows, Changed, Frame, Pace, FIRST_COST};
use crate::motion::intersection;

/// The longest a whole frame may take to send at the link's rate.
pub(in crate::screen::serve) const WITHIN: Duration = Duration::from_secs(1);

/// What waits of the screen while frames go whole.
#[derive(Default)]
pub(super) struct Whole {
    /// The most bytes a frame takes; `None` while frames go in bands.
    most: Option<usize>,
    /// The rows a sweep has still to send, from its top.
    sweep: Option<Rect>,
    /// What changed since the sweep began.
    next: Changed,
}

impl Whole {
    /// All that waits, as one area.
    pub(super) fn waiting(&self) -> Changed {
        self.sweep
            .map_or(Changed::Nothing, Changed::Area)
            .and(self.next)
    }

    /// Forgets all that waits: it went at once ([`Pace::clear_waiting`]).
    pub(super) fn clear(&mut self) {
        self.sweep = None;
        self.next = Changed::Nothing;
    }

    pub(super) fn enabled(&self) -> bool {
        self.most.is_some()
    }
}

impl Pace {
    /// Has frames go whole, each of at most `most` bytes, or in bands, as
    /// before, with `None`. What a sweep left waits for the bands.
    pub(in crate::screen::serve) fn set_whole(&mut self, most: Option<usize>) {
        if most.is_none() && self.whole.enabled() {
            self.above = self.above.and(self.whole.waiting());
            self.whole.clear();
        }
        self.whole.most = most;
    }

    /// True while frames go whole ([`Pace::set_whole`]).
    pub(in crate::screen::serve) fn whole(&self) -> bool {
        self.whole.enabled()
    }

    /// The pixels a frame of `bytes` takes, at what pixels cost of late.
    fn pixels_in(&self, bytes: usize) -> u32 {
        let per_pixel = self.per_pixel.unwrap_or(FIRST_COST).max(0.01);
        (bytes as f64 / per_pixel).min(f64::from(u32::MAX)) as u32
    }

    /// Plans a whole frame ([`Pace::frame`] while [`Pace::whole`]): what
    /// the watch found behind the screen, then all of `unsent` and of what
    /// waited, or, if that takes more than the frame may, the next band of
    /// the sweep. Nothing waits in `later`: this keeps it.
    pub(super) fn whole_frame(
        &mut self,
        unsent: Changed,
        size: Option<(u32, u32)>,
        budget: usize,
        outside: &mut impl FnMut(Rect) -> Vec<Rect>,
    ) -> Frame {
        let Some((w, h)) = size else {
            // A new receiver gets it all.
            return Frame {
                first: Vec::new(),
                now: unsent,
                later: Changed::Nothing,
                parts: None,
            };
        };
        let screen = Rect::new(0, 0, w, h);
        let fresh = match unsent.and(std::mem::take(&mut self.above)) {
            Changed::Area(r) => intersection(r, screen).map_or(Changed::Nothing, Changed::Area),
            Changed::Everything => Changed::Area(screen),
            Changed::Nothing => Changed::Nothing,
        };
        self.focus_left.clear();
        self.waited = 0;
        self.lower = None;
        let first: Vec<Rect> = self
            .take_resend()
            .into_iter()
            .filter_map(|r| intersection(r, screen))
            .flat_map(&mut *outside)
            .collect();
        let most = self
            .pixels_in(self.whole.most.unwrap_or(budget))
            .max(self.most_pixels(budget));
        let sweep = match self.whole.sweep.take() {
            Some(sweep) => {
                self.whole.next = self.whole.next.and(fresh);
                sweep
            }
            None => match fresh.and(std::mem::take(&mut self.whole.next)) {
                Changed::Area(all) => intersection(all, screen).unwrap_or(all),
                _ => {
                    return Frame {
                        first,
                        now: Changed::Nothing,
                        later: Changed::Nothing,
                        parts: Some(Vec::new()),
                    }
                }
            },
        };
        let rows = band_rows(sweep, most);
        let band = Rect::new(sweep.x, sweep.y, sweep.w, rows.min(sweep.h));
        if band.h < sweep.h {
            self.whole.sweep = Some(Rect::new(
                sweep.x,
                sweep.y + band.h,
                sweep.w,
                sweep.h - band.h,
            ));
        }
        Frame {
            first,
            now: Changed::Area(band),
            later: Changed::Nothing,
            parts: Some(outside(band)),
        }
    }
}
