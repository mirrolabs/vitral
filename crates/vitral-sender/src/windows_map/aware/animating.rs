// SPDX-License-Identifier: AGPL-3.0-only
//! Windows that just left or entered the list: minimized, closed, cloaked,
//! restored or opened; and those that took another place or size: moved,
//! maximized or restored from it. The system animates each of them for a moment, drawn
//! by the desktop's composition, while the list already says where it
//! ends.
//!
//! A window minimized leaves the list at once, while it still shrinks
//! towards the taskbar over its last place: its tiles were then the
//! desktop's, which never shows the video, and the browser's last pictures
//! went exactly, in slow whole frames, pieces of it staying on a device for
//! a moment. For [`ANIMATES_FOR`], the tiles of a window's last place show
//! the video, whatever is now below it, but those of a window that was
//! above it; and a window that just entered the list shows its change,
//! however small. Its tiles go back to exact once the animation is still,
//! as any others. A window that took another place or size shows the
//! video in its last places too, each of them for [`ANIMATES_FOR`]: a
//! window restored from maximized, or moved, left the desktop where it had
//! been, and a phone showed bands of the old window there until they went
//! exactly.

use std::time::{Duration, Instant};

use super::{Aware, Map, WindowRect, MIXED};
use crate::motion::TILE;

/// How long a window that left or entered the list animates: some 200 to
/// 300 ms for a minimize, a restore, an open or a close, and a picture's
/// delay of the list; longer when a finger started it, as a phone's did,
/// whose last bands of a minimized browser went exactly, slowly, past
/// 500 ms.
pub(super) const ANIMATES_FOR: Duration = Duration::from_secs(1);
/// The most last places of one window kept while it moves: some half a
/// second of a drag at the pace of the window list.
const PLACES_KEPT: usize = 32;
/// The fewest tiles a window that animates covers for its tiles to show the
/// video whatever the tiles' own rules ([`Aware::animating_tiles`]), as
/// many as a change worth the video: a tooltip's softer picture, shown and
/// gone, read as a flicker.
const EAGER_TILES: u64 = 40;

/// How far around a window's last place its edge ring reaches, in pixels:
/// two tiles, as wide as the shadow the system draws around a window. With
/// one tile, a browser dragged on a tablet left lines of its shadow some
/// 60 px below its edge, which went exactly behind the video for 0.6 s.
const RING: u32 = 2 * TILE;

/// A window that left or entered the list at `since`.
#[derive(Debug, Clone)]
pub(super) struct Animating {
    /// Its place, the last listed for one that left.
    rect: WindowRect,
    since: Instant,
    /// The windows listed above one that left, as it left; none for one
    /// that entered, which is listed itself.
    above: Vec<u64>,
    entered: bool,
}

impl Aware {
    /// Notes the windows of `list` that entered it since the last look,
    /// and those of the last look that left it, at `now`, but the shell's,
    /// those of `shell` now and of [`Aware::shell`] before; forgets those
    /// that stopped animating. The first look notes none.
    pub(super) fn note_listed(&mut self, list: &[WindowRect], shell: &[u64], now: Instant) {
        self.animating
            .retain(|a| now.saturating_duration_since(a.since) < ANIMATES_FOR);
        if let Some(before) = self.listed.replace(list.to_vec()) {
            // The shell's windows never play, though they come and go.
            for (index, w) in before.iter().enumerate() {
                if self.shell.contains(&w.id) {
                    continue;
                }
                // Gone, or of another place or size: its last place animates.
                let above = || before[..index].iter().map(|b| b.id).collect();
                match list.iter().find(|n| n.id == w.id) {
                    None => self.note(*w, above(), now),
                    Some(n) if n != w => self.note_left(*w, above(), now),
                    Some(_) => {}
                }
            }
            for w in list {
                if !before.iter().any(|b| b.id == w.id) && !shell.contains(&w.id) {
                    self.note(*w, Vec::new(), now);
                    if let Some(a) = self.animating.last_mut() {
                        a.entered = true;
                    }
                }
            }
        }
    }

    fn note(&mut self, rect: WindowRect, above: Vec<u64>, since: Instant) {
        self.animating.retain(|a| a.rect.id != rect.id);
        self.animating.push(Animating {
            rect,
            since,
            above,
            entered: false,
        });
    }

    /// Notes `rect`, a place window `rect.id` left at `since` for another,
    /// beside its other last places, the oldest of more than
    /// [`PLACES_KEPT`] forgotten.
    fn note_left(&mut self, rect: WindowRect, above: Vec<u64>, since: Instant) {
        let id = rect.id;
        self.animating.push(Animating {
            rect,
            since,
            above,
            entered: false,
        });
        let places = self.animating.iter().filter(|a| a.rect.id == id).count();
        if places > PLACES_KEPT {
            if let Some(oldest) = self.animating.iter().position(|a| a.rect.id == id) {
                self.animating.remove(oldest);
            }
        }
    }

    /// The tiles of `kept` for `map` and `list` that animate: those of a
    /// window that entered the list, and those in a window's last place
    /// ([`Aware::in_animation`]). They show the video whatever the tiles'
    /// own rules: a taskbar's preview of a window slid up as a band too
    /// thin, then too lately out of the video, and opened exactly, in a
    /// grid of tiles.
    pub(super) fn animating_tiles(
        &self,
        map: &Map,
        list: &[WindowRect],
        kept: &[(u32, u32)],
    ) -> Vec<(u32, u32)> {
        let large = |r: &WindowRect| {
            u64::from(r.width.div_ceil(TILE)) * u64::from(r.height.div_ceil(TILE)) >= EAGER_TILES
        };
        let eager: Vec<&Animating> = self.animating.iter().filter(|a| large(&a.rect)).collect();
        if eager.is_empty() {
            return Vec::new();
        }
        kept.iter()
            .copied()
            .filter(|&t| {
                let id = list.get(map.at(t) as usize).map(|w| w.id);
                let opened = eager.iter().any(|a| a.entered && Some(a.rect.id) == id);
                let left = eager.iter().any(|a| !a.entered && reaches(&a.rect, t));
                opened || left && self.in_animation(map, list, t)
            })
            .collect()
    }

    /// True if window `id` entered the list within [`ANIMATES_FOR`], even if
    /// it moved since: a window brought from another monitor slides in as
    /// a thin band at the edge, and went exactly, in a grid of tiles, once
    /// it moved.
    pub(super) fn entered(&self, id: u64) -> bool {
        self.animating.iter().any(|a| a.entered && a.rect.id == id)
    }

    /// True if tile `t` of `map` for `list` lies in the last place of a
    /// window that left the list, or took another place or size, while it
    /// animates, and neither that window itself nor one that was listed
    /// above it, as a taskbar, owns the tile now: of a window moved, only
    /// what it uncovered. Its own tiles there, most of its last place,
    /// entered and left the video again and again while it was dragged,
    /// their exact pixels sent again each time, 40 to 100 Mbit/s.
    ///
    /// The last place includes its edge ring ([`reaches`]): the tiles the
    /// window covered less than half of, and those its shadow reached. They
    /// change with the animation, and going exactly on their own they left
    /// the window's old edge on a device, a thin line, after the tiles
    /// beside them had gone back to exact.
    pub(super) fn in_animation(&self, map: &Map, list: &[WindowRect], t: (u32, u32)) -> bool {
        self.place_of(map, list, t).is_some()
    }

    /// The index in [`Aware::animating`] of the last place tile `t` lies in
    /// ([`Aware::in_animation`]), a place that covers the tile before one
    /// whose edge ring only reaches it.
    fn place_of(&self, map: &Map, list: &[WindowRect], t: (u32, u32)) -> Option<usize> {
        let owner = map.at(t);
        if owner == MIXED {
            return None;
        }
        let id = list.get(owner as usize).map(|w| w.id);
        let left = |a: &Animating| {
            !a.entered && id.is_none_or(|id| id != a.rect.id && !a.above.contains(&id))
        };
        let animating = &self.animating;
        (animating.iter().position(|a| left(a) && covers(&a.rect, t))).or_else(|| {
            animating
                .iter()
                .position(|a| left(a) && reaches(&a.rect, t))
        })
    }
}

impl Aware {
    /// The owner of each tile of `map` for `list` as the fence has it: the
    /// map's, but in the last place of a window that left the list while
    /// it animates ([`Aware::in_animation`]), an owner of its own, so that
    /// the tiles around what moves there stay within that place.
    ///
    /// Returns the owners, and for each tile whether it is of a place's edge
    /// ring only ([`reaches`]): such a tile joins the place, but does not
    /// enter the video as a tile around what moves, so that the desktop
    /// beside a menu that closes stays exact where it did not change.
    pub(super) fn animated_owners(&self, map: &Map, list: &[WindowRect]) -> (Vec<u32>, Vec<bool>) {
        let mut owner = map.owner.clone();
        let mut ring = vec![false; owner.len()];
        if self.animating.iter().all(|a| a.entered) {
            return (owner, ring);
        }
        for (i, o) in owner.iter_mut().enumerate() {
            let t = (i as u32 % map.columns, i as u32 / map.columns);
            if let Some(k) = self.place_of(map, list, t) {
                *o = MIXED - 1 - k as u32;
                ring[i] = !covers(&self.animating[k].rect, t);
            }
        }
        (owner, ring)
    }
}

/// True if at least half of tile `t` lies in `rect`.
fn covers(rect: &WindowRect, (c, r): (u32, u32)) -> bool {
    let (x0, y0) = (i64::from(c * TILE), i64::from(r * TILE));
    let (x1, y1) = (x0 + i64::from(TILE), y0 + i64::from(TILE));
    let (rx0, ry0) = (i64::from(rect.x), i64::from(rect.y));
    let (rx1, ry1) = (rx0 + i64::from(rect.width), ry0 + i64::from(rect.height));
    let w = (x1.min(rx1) - x0.max(rx0)).max(0);
    let h = (y1.min(ry1) - y0.max(ry0)).max(0);
    w * h * 2 >= i64::from(TILE * TILE)
}

/// True if tile `t` lies at least in part in `rect` grown by [`RING`] on
/// every side: in the window's place or in its edge ring.
fn reaches(rect: &WindowRect, (c, r): (u32, u32)) -> bool {
    let (x0, y0) = (i64::from(c * TILE), i64::from(r * TILE));
    let (x1, y1) = (x0 + i64::from(TILE), y0 + i64::from(TILE));
    let ring = i64::from(RING);
    let (rx0, ry0) = (i64::from(rect.x) - ring, i64::from(rect.y) - ring);
    let rx1 = i64::from(rect.x) + i64::from(rect.width) + ring;
    let ry1 = i64::from(rect.y) + i64::from(rect.height) + ring;
    x1.min(rx1) > x0.max(rx0) && y1.min(ry1) > y0.max(ry0)
}

#[cfg(test)]
mod tests {
    use vitral_proto::Rect;

    use super::*;
    use crate::screen::moves::Seen;

    fn window(id: u64, x: i32, y: i32, width: u32, height: u32) -> WindowRect {
        WindowRect {
            id,
            x,
            y,
            width,
            height,
        }
    }

    /// What a look at `now` of a 640 by 480 screen lets show of `touched`:
    /// a taskbar on top, a browser if `browser`, and the desktop.
    fn look(aware: &mut Aware, browser: bool, touched: &[(u32, u32)], now: Instant) -> usize {
        let mut list = vec![window(9, 0, 448, 640, 32)];
        if browser {
            list.push(window(1, 0, 0, 640, 448));
        }
        list.push(window(8, 0, 0, 640, 480));
        let seen = Seen {
            now: list,
            stacked: true,
            aware: true,
            shell: vec![9, 8],
            ..Seen::default()
        };
        let grid = Rect::new(0, 0, 640, 480);
        let (map, list, _) = aware.look(seen, (640, 480), grid, now).expect("listed");
        let shown = vec![false; map.owner.len()];
        let (kept, _) = aware.filter((&map, &list), touched.to_vec(), (&shown, false), now);
        kept.len()
    }

    #[test]
    fn a_window_minimized_animates_over_the_desktop_for_a_moment_but_not_the_taskbar() {
        let start = Instant::now();
        let mut aware = Aware::new("test");
        // The browser's area and the taskbar change.
        let area: Vec<(u32, u32)> = (0..15).flat_map(|r| (0..20).map(move |c| (c, r))).collect();
        assert_eq!(look(&mut aware, true, &[], start), 0);
        // Minimized: listed no more, it shrinks over the desktop.
        let at = start + Duration::from_millis(16);
        assert_eq!(look(&mut aware, false, &area, at), 20 * 14);
        // Over: the desktop's own changes, a selection rectangle, go
        // exactly again.
        let later = at + ANIMATES_FOR;
        assert_eq!(look(&mut aware, false, &area, later), 0);
    }

    #[test]
    fn the_edge_ring_of_a_last_place_animates_with_it_and_plays_no_window_below() {
        let start = Instant::now();
        let mut aware = Aware::new("test");
        let grid = Rect::new(0, 0, 640, 480);
        // A window over a browser: its right edge covers 12 pixels of
        // column 11, its bottom edge 8 pixels of row 8.
        let seen = |shown: bool| Seen {
            now: [window(9, 0, 448, 640, 32), window(2, 64, 64, 300, 200)]
                .into_iter()
                .filter(|w| shown || w.id != 2)
                .chain([window(1, 0, 0, 640, 448), window(8, 0, 0, 640, 480)])
                .collect(),
            stacked: true,
            aware: true,
            shell: vec![9, 8],
            ..Seen::default()
        };
        aware
            .look(seen(true), (640, 480), grid, start)
            .expect("listed");
        // Minimized: its place and the tiles its edges and shadow reach
        // change, the browser's below it.
        let at = start + Duration::from_millis(16);
        let (map, list, fence) = aware
            .look(seen(false), (640, 480), grid, at)
            .expect("listed");
        let place: Vec<(u32, u32)> = (2..9).flat_map(|r| (2..13).map(move |c| (c, r))).collect();
        let shown = vec![false; map.owner.len()];
        let (kept, _) = aware.filter((&map, &list), place.clone(), (&shown, false), at);
        assert_eq!(kept.len(), place.len(), "the edge ring shows the video too");
        assert_eq!(aware.eager.len(), place.len());
        assert!(
            aware.playing(1).is_none(),
            "the browser does not play for it"
        );
        // The ring joins the place's region, but enters only where it
        // changes; a tile past it, two tiles out, is the browser's.
        let index = |(c, r): (u32, u32)| (r * map.columns + c) as usize;
        let (inside, ring, past) = (index((5, 4)), index((11, 4)), index((14, 4)));
        assert!(fence.joins(inside, ring) && !fence.halo(inside, ring));
        assert!(fence.halo(ring, inside));
        assert!(!fence.joins(ring, past));
        assert_eq!(fence.plays(inside), Some(false));
        // The browser's own change beside it, a caret, stays exact.
        let (kept, _) = aware.filter((&map, &list), vec![(15, 4)], (&shown, false), at);
        assert!(kept.is_empty());
    }

    #[test]
    fn a_window_restored_from_maximized_animates_over_its_last_place() {
        let start = Instant::now();
        let mut aware = Aware::new("test");
        let shot = |aware: &mut Aware, browser: WindowRect, touched: &[(u32, u32)], now| {
            let seen = Seen {
                now: vec![
                    window(9, 0, 448, 640, 32),
                    browser,
                    window(8, 0, 0, 640, 480),
                ],
                stacked: true,
                aware: true,
                shell: vec![9, 8],
                ..Seen::default()
            };
            let grid = Rect::new(0, 0, 640, 480);
            let (map, list, _) = aware.look(seen, (640, 480), grid, now).expect("listed");
            let shown = vec![false; map.owner.len()];
            let (kept, _) = aware.filter((&map, &list), touched.to_vec(), (&shown, false), now);
            kept.len()
        };
        assert_eq!(shot(&mut aware, window(1, 0, 0, 640, 448), &[], start), 0);
        // Restored: smaller, the desktop below where its bottom was.
        let band: Vec<(u32, u32)> = (12..14)
            .flat_map(|r| (0..20).map(move |c| (c, r)))
            .collect();
        let at = start + Duration::from_millis(16);
        assert_eq!(shot(&mut aware, window(1, 64, 64, 320, 256), &band, at), 40);
        // Over: the desktop's own changes go exactly again.
        let later = at + ANIMATES_FOR;
        assert_eq!(
            shot(&mut aware, window(1, 64, 64, 320, 256), &band, later),
            0
        );
        // Moved right by a tile: the desktop it left, column 2, plays.
        let left: Vec<(u32, u32)> = (2..10).map(|r| (2, r)).collect();
        let then = later + Duration::from_millis(16);
        assert_eq!(
            shot(&mut aware, window(1, 96, 64, 320, 256), &left, then),
            8
        );
        // Its own tiles in its last place, a small change, do not.
        let own = vec![(5, 5), (6, 5)];
        let next = then + Duration::from_millis(16);
        assert_eq!(
            shot(&mut aware, window(1, 128, 64, 320, 256), &own, next),
            0
        );
    }

    #[test]
    fn a_window_brought_in_from_another_monitor_plays_while_it_slides_in() {
        let start = Instant::now();
        let mut aware = Aware::new("test");
        assert_eq!(look(&mut aware, false, &[], start), 0);
        let shot = |aware: &mut Aware, x: i32, column: u32, now| {
            let browser = window(1, x, 64, 320, 256);
            let seen = Seen {
                now: vec![
                    window(9, 0, 448, 640, 32),
                    browser,
                    window(8, 0, 0, 640, 480),
                ],
                stacked: true,
                aware: true,
                shell: vec![9, 8],
                ..Seen::default()
            };
            let grid = Rect::new(0, 0, 640, 480);
            let (map, list, _) = aware.look(seen, (640, 480), grid, now).expect("listed");
            let shown = vec![false; map.owner.len()];
            let edge: Vec<(u32, u32)> = (2..10).map(|r| (column, r)).collect();
            let (kept, _) = aware.filter((&map, &list), edge, (&shown, false), now);
            (kept.len(), aware.eager.len())
        };
        // At the left edge, a band one tile wide, then the next.
        let at = start + Duration::from_millis(16);
        assert_eq!(shot(&mut aware, -288, 0, at), (8, 8));
        let next = at + Duration::from_millis(16);
        assert_eq!(shot(&mut aware, -256, 1, next), (8, 8));
    }

    #[test]
    fn a_window_that_opens_animates_whatever_the_tiles_rules_but_a_tooltip() {
        let start = Instant::now();
        let mut aware = Aware::new("test");
        assert_eq!(look(&mut aware, false, &[], start), 0);
        // A browser opens: its first step, a thin band, animates.
        let band: Vec<(u32, u32)> = (0..20).map(|c| (c, 13)).collect();
        let at = start + Duration::from_millis(16);
        assert_eq!(look(&mut aware, true, &band, at), 20);
        assert_eq!(aware.eager.len(), 20);
        // A tooltip, two tiles by one, does not.
        let seen = Seen {
            now: vec![window(7, 32, 32, 64, 32), window(8, 0, 0, 640, 480)],
            stacked: true,
            aware: true,
            shell: vec![8],
            ..Seen::default()
        };
        let mut aware = Aware::new("test");
        let grid = Rect::new(0, 0, 640, 480);
        let base = Seen {
            now: vec![window(8, 0, 0, 640, 480)],
            ..seen.clone()
        };
        aware.look(base, (640, 480), grid, start).expect("listed");
        let (map, list, _) = aware.look(seen, (640, 480), grid, at).expect("listed");
        let shown = vec![false; map.owner.len()];
        let tip = vec![(1, 1), (2, 1)];
        let (kept, _) = aware.filter((&map, &list), tip, (&shown, false), at);
        assert_eq!((kept.len(), aware.eager.len()), (2, 0));
    }

    #[test]
    fn a_window_restored_shows_its_change_however_small() {
        let start = Instant::now();
        let mut aware = Aware::new("test");
        assert_eq!(look(&mut aware, false, &[], start), 0);
        // Restored: listed again, its first step a few tiles.
        let small = [(1, 12), (2, 12), (1, 13), (2, 13)];
        let at = start + Duration::from_millis(16);
        assert_eq!(look(&mut aware, true, &small, at), 4);
        // Later, a change that small goes exactly.
        let later = at + ANIMATES_FOR;
        assert_eq!(look(&mut aware, true, &small, later), 0);
    }
}
