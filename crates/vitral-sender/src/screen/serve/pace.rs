// SPDX-License-Identifier: AGPL-3.0-only
//! Large exact updates go in bands, a frame each, rather than at once. As
//! a scroll on a tablet ended, its video stopped and the whole 2560 by 1344
//! area went losslessly in one frame of megabytes over a Wi-Fi link already
//! at a 45 ms round trip: nothing more reached the tablet for 7 s, and its
//! link was taken for dead. A band is at most [`MOST_PIXELS`]; the rest
//! waits for the next frame, which goes as soon as the link has room, so a
//! large change still arrives within a few frames.
//!
//! What answers the hand goes before the rest: while the device's pointer,
//! finger or keys act ([`super::focus`]), what changed in the area around
//! them goes first in each frame, up to [`FOCUS_SHARE`] of what the frame
//! may carry, and the bands follow in what is left of it. A frame weighs
//! what it weighed; only the order changes.
//!
//! The first band is where the user looks: around the row the device's
//! pointer or finger last was, so that what it scrolled or opened turns
//! sharp there first. The bands below it follow, then those above it. While
//! the screen keeps changing below (a video, an animation), what is above
//! gets its turn every few frames rather than waiting for the screen to be
//! still: a phone showed the top rows of its screen, its taskbar's edge,
//! with the picture of before for seconds after a window was maximized.
//!
//! What is below gets its turn too, by turns with what is above, band by
//! band down from where its last turn ended: what changes is one rectangle,
//! and a change that goes on where the user looks, a video under the
//! pointer, joined again every frame with what waited below it, so that the
//! first band was always the same. A phone's taskbar clock below a video
//! waited for 4.9 s, and the exact pixels of still tiles below a window
//! dragged as video, which the video shows over until they went
//! ([`crate::video`]), for as long as the drag.
//!
//! A band that goes all as video sends nothing, and takes no frame: the
//! next band goes in its place, in the same frame. A video under the
//! pointer took the band of every frame, and what waited above it, the
//! exact pixels of the top of a tablet's screen to go below the video's
//! softer picture, went a band every eight frames: some 90 frames for its
//! top 256 rows, while the video showed there over what stood still.
//!
//! What the sender's watch finds behind the screen ([`super::watch`])
//! goes first in the next frame, before the bands, wherever it waits; and
//! so does a small change where the device shows the exact screen, a
//! taskbar below a window that left ([`ahead`]). While the video shows in
//! what waits, the rows where it does not show go before those that refill
//! below it ([`seen`]).
//!
//! For a receiver whose video cannot carry what moves, frames go whole
//! instead ([`whole`]): each takes all that waits, so that the receiver
//! never shows a picture in pieces.

use vitral_proto::{Message, Rect};

use super::super::latest::Changed;
use crate::motion::intersection;

mod ahead;
mod rows;
mod seen;
mod whole;
pub(super) use ahead::look;
use rows::{band_rows, split};
pub(super) use whole::WITHIN;

/// The most pixels of the screen an exact update takes in one frame at normal
/// compression ratios: a tablet's whole width by 200 rows.
const MOST_PIXELS: u32 = 2560 * 200;
/// Higher pixel cap allowed once measured `per_pixel` cost proves compact
/// desktop packing (`Encoding::Packed`, `< 0.12 B/px`), still strictly
/// bounded by the link's byte budget so video-to-exact refills clear quickly.
const PACKED_MOST_PIXELS: u32 = 2560 * 512;
const PACKED_COST_THRESHOLD: f64 = 0.12;
const LEAST_ROWS: u32 = 8;
/// A change of fewer pixels goes whole, whatever the budget: what is typed,
/// a button lit.
const WHOLE: u32 = 256 * 256;
/// What a pixel costs at first, in bytes, before frames say: text and
/// flat colours cost far less, a photograph more.
const FIRST_COST: f64 = 0.5;

/// How many frames in a row what waits above or below may wait while
/// there is more where the user looks, before a band of it goes.
const ABOVE_WAITS: u32 = 4;

/// The share of a frame's pixels that what changed around the device's
/// input may take, in quarters: the bands keep the rest, so that what waits
/// elsewhere, a taskbar below a video, still goes while the hand acts.
const FOCUS_SHARE: u32 = 3;
/// The most parts of the focus that wait for the next frames.
const FOCUS_LEFT: usize = 4;
/// The most bands that go all as video one frame passes over: high enough to
/// drain a full-screen video-covered area in one pass even at tight budgets
/// instead of leaving empty leftover bands for extra spin frames.
const MOST_SKIPPED: u32 = 256;
/// The most areas found behind the screen that wait to go first.
const RESEND_LEFT: usize = 8;

/// Where a device looks, and what of a large change waits above the bands
/// that went first.
#[derive(Default)]
pub(super) struct Pace {
    /// The row of the device's pointer or finger, when it last moved.
    focus: Option<u32>,
    above: Changed,
    /// Frames in a row that what is above or below has waited; whether the
    /// next turn is below's; and the rows the next bands below and above
    /// start at.
    waited: u32,
    below_next: bool,
    lower: Option<u32>,
    upper: Option<u32>,
    /// What a pixel of the exact updates sent of late cost, in bytes.
    per_pixel: Option<f64>,
    /// What of the focus did not fit in its share of the last frames.
    focus_left: Vec<Rect>,
    /// What goes first of all, wherever it waits.
    ahead: ahead::Ahead,
    /// What the device shows exactly, which goes before a refill.
    seen: seen::Seen,
    /// What waits while frames go whole ([`Pace::set_whole`]).
    whole: whole::Whole,
}

/// What goes in a frame: what changed around the device's input, first,
/// then a band; and what waits for the next frames.
#[derive(Debug, PartialEq)]
pub(super) struct Frame {
    pub first: Vec<Rect>,
    pub now: Changed,
    pub later: Changed,
    /// The parts of the band `now` sent exactly, as `outside` left them;
    /// `None` where `now` is not an area of a screen of known size.
    pub parts: Option<Vec<Rect>>,
}

impl Pace {
    /// Notes where the device's pointer, finger or pen is, from its input.
    pub(super) fn input(&mut self, msg: &Message) {
        if let Message::PointerMotion { y, .. }
        | Message::Touch { y, .. }
        | Message::Pen { y, .. } = *msg
        {
            self.focus = u32::try_from(y).ok();
        }
    }

    /// A frame of exact updates of `pixels` cost `bytes` once coded.
    pub(super) fn coded(&mut self, bytes: usize, pixels: u64) {
        if pixels < 4096 {
            return;
        }
        let cost = bytes as f64 / pixels as f64;
        let last = self.per_pixel.unwrap_or(cost);
        self.per_pixel = Some(0.6 * cost + 0.4 * last);
    }

    /// The most pixels a band takes within `budget` bytes.
    pub(super) fn most_pixels(&self, budget: usize) -> u32 {
        let per_pixel = self.per_pixel.unwrap_or(FIRST_COST).max(0.01);
        let cap = if self.per_pixel.is_some_and(|p| p < PACKED_COST_THRESHOLD) {
            PACKED_MOST_PIXELS
        } else {
            MOST_PIXELS
        };
        (budget as f64 / per_pixel).min(f64::from(cap)) as u32
    }

    /// Whether nothing waits above the bands sent, or of a sweep.
    pub(super) fn idle(&self) -> bool {
        self.above == Changed::Nothing && self.whole.waiting() == Changed::Nothing
    }

    /// Forgets rows waiting above and band sweep state after the full waiting
    /// area has been handled at once.
    pub(super) fn clear_waiting(&mut self) {
        self.above = Changed::Nothing;
        self.waited = 0;
        self.lower = None;
        self.upper = None;
        self.focus_left.clear();
        self.whole.clear();
    }

    /// Whether `unsent`, with what waits above, takes more than a frame of
    /// `budget` bytes on a screen of `size`: only then does the order of
    /// its parts matter.
    pub(super) fn paced(&self, unsent: Changed, size: Option<(u32, u32)>, budget: usize) -> bool {
        self.waiting(unsent, size)
            .is_some_and(|area| band_rows(area, self.most_pixels(budget)) < area.h)
    }

    /// What of the screen of `size` waits to be sent: `unsent` and what
    /// waits above.
    pub(super) fn waiting(&self, unsent: Changed, size: Option<(u32, u32)>) -> Option<Rect> {
        let (w, h) = size?;
        let screen = Rect::new(0, 0, w, h);
        match unsent.and(self.above).and(self.whole.waiting()) {
            Changed::Area(r) => intersection(r, screen),
            Changed::Everything => Some(screen),
            Changed::Nothing => None,
        }
    }

    /// Plans one frame of at most `budget` bytes, in this order:
    ///
    /// 1. areas the watch found stale on the receiver ([`Pace::resend`]),
    ///    and small changes outside the video ([`Pace::ahead`]);
    /// 2. what waits where no video shows, while the video shows in what
    ///    waits ([`Pace::seen`]);
    /// 3. the pending part of `focus`, the area around the device's input
    ///    ([`super::focus`]);
    /// 4. bands of `unsent`, in the budget that remains ([`Pace::bands`]).
    ///
    /// `outside` clips an area to the parts no video covers. A band clipped to
    /// nothing is carried by the video layer, so the next band is taken.
    /// While frames go whole ([`Pace::set_whole`]), the frame takes all that
    /// waits instead, focus or not.
    pub(super) fn frame(
        &mut self,
        unsent: Changed,
        size: Option<(u32, u32)>,
        budget: usize,
        focus: Option<Rect>,
        mut outside: impl FnMut(Rect) -> Vec<Rect>,
    ) -> Frame {
        if self.whole() {
            return self.whole_frame(unsent, size, budget, &mut outside);
        }
        let most = self.most_pixels(budget);
        let (planned, ahead) = self.first(unsent, size, most, focus);
        let (ahead, focus) = planned.split_at(ahead);
        let mut first: Vec<Rect> = ahead.iter().copied().flat_map(&mut outside).collect();
        let before: u64 = first.iter().map(Rect::area).sum();
        let focus: Vec<Rect> = focus.iter().copied().flat_map(&mut outside).collect();
        // What is seen exactly takes none of the bands' pixels: most of it
        // did not change, and costs nothing ([`seen`]).
        let taken = before + focus.iter().map(Rect::area).sum::<u64>();
        first.extend(self.seen_first(self.waiting(unsent, size), before));
        first.extend(focus);
        let rest = u64::from(most).saturating_sub(taken) as u32;
        let mut unsent = unsent;
        let mut skipped = 0;
        let mut all_parts = Vec::new();
        let mut sent_now = Changed::Nothing;
        let mut acc_px = 0u64;
        loop {
            let remaining = u64::from(rest).saturating_sub(acc_px) as u32;
            let (now, later) = self.bands_of(unsent, size, remaining);
            let band = match now {
                Changed::Area(band) if size.is_some() => band,
                _ => {
                    if all_parts.is_empty() && sent_now == Changed::Nothing {
                        return Frame {
                            first,
                            now,
                            later,
                            parts: None,
                        };
                    }
                    return Frame {
                        first,
                        now: sent_now.and(now),
                        later,
                        parts: Some(all_parts),
                    };
                }
            };
            let parts = outside(band);
            let added_px: u64 = parts.iter().map(Rect::area).sum();
            acc_px += added_px;
            all_parts.extend(parts);
            sent_now = sent_now.and(now);
            let last = later == Changed::Nothing && self.idle();
            if last || skipped >= MOST_SKIPPED {
                return Frame {
                    first,
                    now: sent_now,
                    later,
                    parts: Some(all_parts),
                };
            }
            // A fully non-video band already used its budget share; a partial
            // band whose remaining budget cannot fit another minimum band (or
            // whose `later` still overlaps it) also ends this frame cleanly.
            let min_band = u64::from(band.w).saturating_mul(u64::from(LEAST_ROWS));
            let room = u64::from(rest).saturating_sub(acc_px);
            let overlaps_later =
                matches!(later, Changed::Area(l) if intersection(l, band).is_some());
            if added_px > 0 && (added_px >= band.area() || room < min_band || overlaps_later) {
                return Frame {
                    first,
                    now: sent_now,
                    later,
                    parts: Some(all_parts),
                };
            }
            skipped += 1;
            unsent = later;
        }
    }

    /// The focus ended: what of it waited goes with the bands.
    pub(super) fn unfocus(&mut self) {
        self.focus_left.clear();
    }

    /// What the watch found behind the screen, and the parts of `focus` and
    /// of what of it waits from the last frames, that go before the bands,
    /// within the frame's share of `most` pixels: none while what waits
    /// fits in one band. Returns them, and how many of them are the
    /// watch's and the small changes'.
    fn first(
        &mut self,
        unsent: Changed,
        size: Option<(u32, u32)>,
        most: u32,
        focus: Option<Rect>,
    ) -> (Vec<Rect>, usize) {
        let left = std::mem::take(&mut self.focus_left);
        let area = self.waiting(unsent, size);
        let Some(area) = area.filter(|a| band_rows(*a, most) < a.h) else {
            self.none_ahead();
            self.none_seen();
            return (Vec::new(), 0);
        };
        let share = most / 4 * FOCUS_SHARE;
        let (mut first, taken) = self.go_ahead(area, share);
        let ahead = first.len();
        let mut share = share.saturating_sub(taken);
        for part in focus.into_iter().chain(left) {
            let Some(part) = intersection(part, area) else {
                continue;
            };
            if share < part.w {
                self.focus_left.push(part);
                continue;
            }
            let (now, rest) = self.trim(part, share);
            share -= now.w * now.h;
            first.push(now);
            self.focus_left.extend(rest);
        }
        self.focus_left.truncate(FOCUS_LEFT);
        (first, ahead)
    }

    /// Of `part`, what fits in `share` pixels: all of it, or the rows
    /// around the pointer's or the finger's; and what is left, below them
    /// first.
    fn trim(&self, part: Rect, share: u32) -> (Rect, Vec<Rect>) {
        if part.w.saturating_mul(part.h) <= share {
            return (part, Vec::new());
        }
        let rows = (share / part.w.max(1)).clamp(1, part.h);
        let bottom = part.y + part.h;
        let middle = self.focus.unwrap_or(part.y + part.h / 2);
        let top = middle.saturating_sub(rows / 2).clamp(part.y, bottom - rows);
        let rest = [
            Rect::new(part.x, top + rows, part.w, bottom - top - rows),
            Rect::new(part.x, part.y, part.w, top - part.y),
        ];
        let rest = rest.into_iter().filter(|r| !r.is_empty()).collect();
        (Rect::new(part.x, top, part.w, rows), rest)
    }

    /// What of `unsent` goes in this frame, and what waits for the next, on
    /// a screen of `size` (none yet for a new receiver, which gets it all).
    /// What lies above the first band waits here until all below it went.
    /// The frame with no focus ([`Pace::frame`]).
    #[cfg(test)]
    pub(super) fn bands(
        &mut self,
        unsent: Changed,
        size: Option<(u32, u32)>,
        budget: usize,
    ) -> (Changed, Changed) {
        let most = self.most_pixels(budget);
        self.bands_of(unsent, size, most)
    }

    /// [`Pace::bands`], of `most` pixels at most.
    fn bands_of(
        &mut self,
        unsent: Changed,
        size: Option<(u32, u32)>,
        most: u32,
    ) -> (Changed, Changed) {
        let (now, below, above) = split(unsent, size, self.focus, most);
        self.above = self.above.and(above);
        let Changed::Area(lower) = below else {
            self.lower = None;
            if self.above == Changed::Nothing {
                self.waited = 0;
                return (now, Changed::Nothing);
            }
            if above != Changed::Nothing {
                self.waited += 1;
                if self.waited >= ABOVE_WAITS {
                    self.waited = 0;
                    return (self.above_band(size, most), now);
                }
            } else {
                self.waited = 0;
            }
            return (now, self.take_above(size));
        };
        self.waited += 1;
        if self.waited < ABOVE_WAITS {
            return (now, below);
        }
        // A turn: what was to go now waits, and a band of what waits above
        // or below goes, by turns.
        self.waited = 0;
        let below_turn = self.below_next || self.above == Changed::Nothing;
        self.below_next = !below_turn;
        if !below_turn {
            return (self.above_band(size, most), now.and(below));
        }
        // Below, from where its last band ended.
        let rows = band_rows(lower, most);
        let bottom = lower.y + lower.h;
        let from = self
            .lower
            .filter(|&y| y > lower.y && y < bottom)
            .unwrap_or(lower.y);
        let to = from.saturating_add(rows).min(bottom);
        self.lower = (to < bottom).then_some(to);
        let band = Rect::new(lower.x, from, lower.w, to - from);
        let rest_below = if from == lower.y && to == bottom {
            Changed::Nothing
        } else if to == bottom {
            Changed::Area(Rect::new(lower.x, lower.y, lower.w, from - lower.y))
        } else {
            below
        };
        (Changed::Area(band), now.and(rest_below))
    }

    /// A band of what waits above, from where its last band ended, or from
    /// its top. What waits above takes in the rows above each frame's first
    /// band, which, while the screen keeps changing, reach up to the top
    /// again: a band from the top each turn sent the same rows, and those
    /// below them waited for as long as the change went on, seconds on a
    /// phone whose page scrolled.
    fn above_band(&mut self, size: Option<(u32, u32)>, most: u32) -> Changed {
        let Changed::Area(upper) = self.take_above(size) else {
            self.upper = None;
            return Changed::Nothing;
        };
        let rows = band_rows(upper, most);
        let bottom = upper.y + upper.h;
        let from = self
            .upper
            .filter(|&y| y > upper.y && y < bottom)
            .unwrap_or(upper.y);
        let to = from.saturating_add(rows).min(bottom);
        self.upper = (to < bottom).then_some(to);
        self.above = if from == upper.y && to == bottom {
            Changed::Nothing
        } else if from == upper.y {
            Changed::Area(Rect::new(upper.x, to, upper.w, bottom - to))
        } else if to == bottom {
            Changed::Area(Rect::new(upper.x, upper.y, upper.w, from - upper.y))
        } else {
            Changed::Area(upper)
        };
        Changed::Area(Rect::new(upper.x, from, upper.w, to - from))
    }

    /// What waits above, clipped to the screen, which may have taken
    /// another size since.
    fn take_above(&mut self, size: Option<(u32, u32)>) -> Changed {
        match (std::mem::take(&mut self.above), size) {
            (Changed::Area(r), Some((w, h))) => {
                intersection(r, Rect::new(0, 0, w, h)).map_or(Changed::Nothing, Changed::Area)
            }
            (rest, _) => rest,
        }
    }
}

#[cfg(test)]
mod tests;
