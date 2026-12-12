// SPDX-License-Identifier: AGPL-3.0-only
//! The focus: the part of the screen that answers the device's hand, sent
//! before the rest of a large change ([`super::pace`]). It is a square
//! around where the pointer or finger last was, or around the text cursor
//! when keys are typed and the desktop says where it is (`CARET`); and, for
//! a moment after a click, a tap or a key, it takes in what changes next
//! to it, a menu that opens, a list that unfolds. It ends [`LASTS`] after
//! the last input, and while the device scrolls: what a scroll moves is the
//! whole view, which the engine copies as it goes.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use vitral_proto::{pen, touch, Message, Rect};

use super::{Connected, Latest};
use crate::motion::{intersection, TILE};

/// How long the focus lasts after the device's last input.
pub(super) const LASTS: Duration = Duration::from_millis(300);
/// How long after a click, a tap or a key what changes next to the focus
/// joins it.
const GROWS: Duration = Duration::from_millis(250);
/// Half the side of the square around the pointer, the finger or the text
/// cursor.
const REACH: u32 = 128;
/// The most pixels the focus takes: what changes past that is no answer to
/// the hand but a change of its own, a page shown, a window maximized.
const LARGEST: u64 = 1024 * 768;
/// How far, in pixels of the screen, a finger moves from where it touched
/// to scroll (as [`super::super::latest`] tells it).
const SCROLL_FROM: u32 = 16;

/// Where the device's hand acts.
#[derive(Default)]
pub(super) struct Focus {
    /// Where the pointer or finger last was, and where a finger touched.
    point: Option<(u32, u32)>,
    touched_at: Option<(u32, u32)>,
    /// Where the desktop says the text cursor is.
    caret: Option<Rect>,
    area: Option<Rect>,
    /// When the device last gave input, and when it last clicked, tapped
    /// or typed.
    input_at: Option<Instant>,
    acted_at: Option<Instant>,
    /// Until when the device scrolls.
    scrolling_until: Option<Instant>,
    /// The latest picture whose changes in the focus went.
    went: Option<Instant>,
}

impl Focus {
    /// Takes in one input message of the device, passed on at `now`.
    pub(super) fn input(&mut self, msg: &Message, now: Instant) {
        let point = |x: i32, y: i32| (x.max(0) as u32, y.max(0) as u32);
        match *msg {
            Message::PointerMotion { x, y, .. } => self.at(point(x, y), now, false),
            // A pen works where it touches, as a click does, and draws
            // where it moves.
            Message::Pen { phase, x, y, .. } if phase != pen::OUT => {
                self.at(point(x, y), now, phase == pen::DOWN)
            }
            Message::PointerButton { pressed: true, .. } => {
                if let Some(p) = self.point {
                    self.at(p, now, true);
                }
            }
            Message::PointerAxis { .. } | Message::FingerScroll { .. } => self.scrolled(now),
            Message::Key { pressed: true, .. } | Message::Text { .. } => self.typed(now),
            Message::Touch { phase, x, y, .. } if phase == touch::DOWN => {
                self.touched_at = Some(point(x, y));
                self.at(point(x, y), now, true);
            }
            Message::Touch { phase, x, y, .. } if phase == touch::MOVE => {
                let (x, y) = point(x, y);
                let far = self
                    .touched_at
                    .is_some_and(|(x0, y0)| x.abs_diff(x0).max(y.abs_diff(y0)) >= SCROLL_FROM);
                if far {
                    self.touched_at = None;
                    self.scrolled(now);
                } else {
                    self.at((x, y), now, false);
                }
            }
            _ => {}
        }
    }

    /// Takes in where the desktop says the text cursor is.
    pub(super) fn caret(&mut self, caret: Option<(i32, i32, u16, u16)>) {
        self.caret = caret.map(|(x, y, w, h)| {
            Rect::new(
                x.max(0) as u32,
                y.max(0) as u32,
                u32::from(w).max(1),
                u32::from(h).max(1),
            )
        });
    }

    /// The pointer or finger at `point`: the focus follows it, and takes it
    /// as its centre if it `acted` (a click, a tap). While the device
    /// scrolls, only an act brings the focus back.
    fn at(&mut self, point: (u32, u32), now: Instant, acted: bool) {
        self.point = Some(point);
        if acted {
            self.scrolling_until = None;
        } else if self.scrolling_until.is_some_and(|until| now < until) {
            return;
        }
        let inside = self
            .area
            .is_some_and(|a| intersection(a, Rect::new(point.0, point.1, 1, 1)).is_some());
        if acted || !inside {
            self.set(square(point));
        }
        self.input_at = Some(now);
        if acted {
            self.acted_at = Some(now);
        }
    }

    /// A key typed: the focus goes to the text cursor, where known.
    fn typed(&mut self, now: Instant) {
        self.scrolling_until = None;
        if let Some(caret) = self.caret {
            let centre = (caret.x + caret.w / 2, caret.y + caret.h / 2);
            self.set(square(centre).union(caret));
        } else if self.area.is_none() {
            let Some(point) = self.point else {
                return;
            };
            self.set(square(point));
        }
        self.input_at = Some(now);
        self.acted_at = Some(now);
    }

    /// The device scrolls: no focus until [`LASTS`] after, or until it
    /// clicks, taps or types.
    pub(super) fn scrolled(&mut self, now: Instant) {
        self.area = None;
        self.went = None;
        self.scrolling_until = Some(now + LASTS);
    }

    fn set(&mut self, area: Rect) {
        if self.area != Some(area) {
            self.area = Some(area);
            self.went = None;
        }
    }

    /// The focus at `now`, if the device gave input within [`LASTS`].
    pub(super) fn area(&mut self, now: Instant) -> Option<Rect> {
        if self
            .input_at
            .is_none_or(|at| now.saturating_duration_since(at) > LASTS)
        {
            self.area = None;
            self.went = None;
        }
        self.area
    }

    /// When the device last clicked, tapped or typed, if that was less
    /// than [`GROWS`] before `now`.
    fn growing(&self, now: Instant) -> Option<Instant> {
        self.acted_at
            .filter(|&at| now.saturating_duration_since(at) <= GROWS)
    }

    /// Takes in what changed next to the focus since the device acted:
    /// the tiles of [`crate::motion::TILE`] pixels a side that `touched`
    /// lists, as (column, row), joined to the focus side by side or corner
    /// to corner, on a screen of `size`. A change that reaches past
    /// [`LARGEST`] is no answer to the hand: the focus stays as it was.
    pub(super) fn grow(&mut self, touched: &[(u32, u32)], (w, h): (u32, u32)) {
        let Some(area) = self.area else {
            return;
        };
        let tiles: HashSet<(u32, u32)> = touched.iter().copied().collect();
        let mut queue: Vec<(u32, u32)> = tiles
            .iter()
            .copied()
            .filter(|&t| intersection(tile(t), area).is_some())
            .collect();
        let mut seen: HashSet<(u32, u32)> = queue.iter().copied().collect();
        let mut bounds: Option<Rect> = None;
        while let Some(t) = queue.pop() {
            let grown = bounds.map_or(tile(t), |b| b.union(tile(t)));
            if grown.area() > LARGEST {
                return;
            }
            bounds = Some(grown);
            let (c, r) = t;
            for n in [
                (c.wrapping_sub(1), r.wrapping_sub(1)),
                (c, r.wrapping_sub(1)),
                (c + 1, r.wrapping_sub(1)),
                (c.wrapping_sub(1), r),
                (c + 1, r),
                (c.wrapping_sub(1), r + 1),
                (c, r + 1),
                (c + 1, r + 1),
            ] {
                if tiles.contains(&n) && seen.insert(n) {
                    queue.push(n);
                }
            }
        }
        let grown = bounds
            .and_then(|b| intersection(b, Rect::new(0, 0, w, h)))
            .map_or(area, |b| area.union(b));
        if grown.area() <= LARGEST {
            self.area = Some(grown);
        }
    }

    /// What of the focus the tiles `touched` (as in [`Focus::grow`])
    /// changed: the rectangle around them, within the focus.
    pub(super) fn changed(&self, touched: &[(u32, u32)]) -> Option<Rect> {
        let area = self.area?;
        touched
            .iter()
            .filter_map(|&t| intersection(tile(t), area))
            .reduce(Rect::union)
    }
}

/// The square around `point`.
fn square((x, y): (u32, u32)) -> Rect {
    let (x0, y0) = (x.saturating_sub(REACH), y.saturating_sub(REACH));
    Rect::new(x0, y0, x + REACH - x0, y + REACH - y0)
}

/// The pixels of the tile at (column, row).
fn tile((c, r): (u32, u32)) -> Rect {
    Rect::new(c * TILE, r * TILE, TILE, TILE)
}

/// What of the focus waits to go first in this frame of `budget` bytes,
/// what changed in it since its last changes went, found only while the
/// focus lasts and what waits takes more than a frame.
pub(super) fn waiting(c: &mut Connected, latest: &Latest, budget: usize) -> Option<Rect> {
    let now = Instant::now();
    if c.focus.area(now).is_none() {
        c.pace.unfocus();
        return None;
    }
    if !c.pace.paced(c.unsent, c.size, budget) {
        return None;
    }
    if let (Some(since), Some(size)) = (c.focus.growing(now), c.size) {
        let (tiles, _) = latest.tiles_since(Some(since), (0, 0));
        c.focus.grow(&tiles, size);
    }
    let (tiles, at) = latest.tiles_since(c.focus.went, (0, 0));
    let changed = c.focus.changed(&tiles);
    c.focus.went = at;
    changed
}

#[cfg(test)]
mod tests;
