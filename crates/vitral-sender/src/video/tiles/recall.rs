// SPDX-License-Identifier: AGPL-3.0-only
//! The memory of tiles that went in and out of the video: what moves at
//! intervals, a page's small animations, a banner repainted every few
//! hundred milliseconds, entered the video at each change and left it
//! [`super::SETTLE`] later, and its sharpness and colours flickered with
//! each swap. A tile that entered the video again within [`RECALL`] of
//! leaving it, and left it again, enters it a third time only once it has
//! changed in pictures no more than [`STREAK_GAP`] apart for [`SUSTAINED`],
//! as a film does; until then, what changes there goes exactly, and the
//! memory lasts while it does. A tile that entered the video once, a page
//! shown as a tab opened, enters it again at once, a film that starts
//! there. The layer itself rests only once no tile has shown it for
//! [`REST_AFTER`], so that it does not hide and show again at each change.

use std::time::{Duration, Instant};

use super::Tiles;

/// How long a tile that left the video, or was held exact, is remembered.
const RECALL: Duration = Duration::from_secs(1);
/// The longest gap between pictures that changed a tile within one motion:
/// what changes less often than ten times a second moves at intervals.
const STREAK_GAP: Duration = Duration::from_millis(100);
/// How long a tile held exact must keep changing to enter the video again:
/// longer than a page's transitions, as long as motion that holds exact
/// pixels back (`refill::MOVING_HOLDS`).
const SUSTAINED: Duration = Duration::from_millis(500);
/// How long a layer shown only in its moving tiles stays shown, with none,
/// before it rests (`ReceiverVideo::rest`).
const REST_AFTER: Duration = Duration::from_secs(1);
/// Frame-wide moving changes covering at least `1 / LARGE_SHARE` of the
/// screen's tiles (e.g. scrolling a page or switching tabs) are never held
/// exact by oscillation recall and clear stale recall from the previous view.
const LARGE_SHARE: usize = 4;
/// A change of one region of this many tiles or more, some 550 by 550
/// pixels, an eighth of a phone's 2340 by 1080 screen, is never held exact
/// either: no small animation, and held exact, half of a playing window
/// went exactly in each picture, 15 to 30 MB every 2 s, and slowed the
/// sender to 5 pictures a second, too few to make the streak that let it
/// play again.
const HELD_LEAST: usize = 300;

/// What the tiles remember: when each last left the video, or was held
/// exact; whether it entered the video within [`RECALL`] of leaving it;
/// and since when and until when it kept changing.
#[derive(Default)]
pub(super) struct Recall {
    left: Vec<Option<Instant>>,
    again: Vec<bool>,
    streak: Vec<Option<(Instant, Instant)>>,
    /// When the layer last showed some tile, or was shown again.
    active: Option<Instant>,
    /// The tiles of a window that animates in this look
    /// ([`crate::windows_map`]): they show the video whatever these rules.
    pub(super) eager: Vec<bool>,
}

impl Recall {
    /// Since when and until when tile `i` kept changing, if it did.
    pub(super) fn streak(&self, i: usize) -> Option<(Instant, Instant)> {
        self.streak.get(i).copied().flatten()
    }

    pub(super) fn new(count: usize) -> Self {
        Self {
            left: vec![None; count],
            again: vec![false; count],
            streak: vec![None; count],
            active: None,
            eager: vec![false; count],
        }
    }
}

impl Tiles {
    /// Notes that the tiles `touched` changed at `now`, each extending its
    /// streak of changes or starting a new one.
    pub(super) fn note_changes(&mut self, touched: &[(u32, u32)], now: Instant) {
        for &(c, r) in touched {
            if c >= self.columns || r >= self.rows {
                continue;
            }
            let streak = &mut self.recall.streak[(r * self.columns + c) as usize];
            *streak = match *streak {
                Some((since, last)) if now.saturating_duration_since(last) <= STREAK_GAP => {
                    Some((since, now))
                }
                _ => Some((now, now)),
            };
        }
    }

    /// The tiles `eager` animate in this look, and no others.
    pub(super) fn animate(&mut self, eager: &[(u32, u32)]) {
        self.recall.eager.fill(false);
        for &(c, r) in eager {
            if c < self.columns && r < self.rows {
                self.recall.eager[(r * self.columns + c) as usize] = true;
            }
        }
    }

    /// True if tile `i` left the video within [`RECALL`] of `now`.
    fn left_lately(&self, i: usize, now: Instant) -> bool {
        self.recall.left[i].is_some_and(|t| now.saturating_duration_since(t) < RECALL)
    }

    /// True if tile `i` stays exact at `now`: it went in and out of the
    /// video lately, and has not kept changing for [`SUSTAINED`] since.
    pub(super) fn held_exact(&self, i: usize, now: Instant) -> bool {
        let sustained = self.recall.streak[i].is_some_and(|(since, last)| {
            now.saturating_duration_since(since) >= SUSTAINED
                && now.saturating_duration_since(last) <= STREAK_GAP
        });
        !self.shown[i] && self.recall.again[i] && self.left_lately(i, now) && !sustained
    }

    /// Filters accepted moving components through oscillation recall at `now`.
    ///
    /// Decisions apply per connected component (all or nothing) so a single
    /// moving region never splits into checkerboard video and lossless tiles:
    /// - Frame-wide changes covering at least `1 / LARGE_SHARE` of the screen
    ///   (scrolls, page switches) bypass recall and clear stale per-tile
    ///   history from the previous view.
    /// - Changes driven by a finger drag (`self.drag`) bypass recall.
    /// - Smaller components stay exact as a whole when at least half of their
    ///   tiles are [`Self::held_exact`], refreshing their memory.
    pub(super) fn recalled_components(
        &mut self,
        components: Vec<Vec<(u32, u32)>>,
        now: Instant,
    ) -> Vec<(u32, u32)> {
        let total: usize = components.iter().map(Vec::len).sum();
        let large_viewport = total.saturating_mul(LARGE_SHARE) >= self.shown.len();
        let mut kept = Vec::with_capacity(total);
        for change in components {
            let animates = change
                .iter()
                .any(|&(c, r)| self.recall.eager[(r * self.columns + c) as usize]);
            let large = change.len() >= HELD_LEAST;
            if large_viewport || animates || large {
                for &(c, r) in &change {
                    let i = (r * self.columns + c) as usize;
                    self.recall.left[i] = None;
                    self.recall.again[i] = false;
                }
                kept.extend(change);
                continue;
            }
            if self.drag {
                kept.extend(change);
                continue;
            }
            let held = change
                .iter()
                .filter(|&&(c, r)| self.held_exact((r * self.columns + c) as usize, now))
                .count();
            if held * 2 >= change.len() {
                for &(c, r) in &change {
                    let i = (r * self.columns + c) as usize;
                    if self.held_exact(i, now) {
                        self.recall.left[i] = Some(now);
                    }
                }
            } else {
                kept.extend(change);
            }
        }
        kept
    }

    /// Tile `i`, which did not show the video, enters it at `now`.
    pub(super) fn entered(&mut self, i: usize, now: Instant) {
        self.recall.again[i] = self.left_lately(i, now);
    }

    /// Tile `i` left the video at `now`.
    pub(super) fn left(&mut self, i: usize, now: Instant) {
        self.recall.left[i] = Some(now);
    }

    /// The layer showed at `now`, or showed some tile.
    pub(in crate::video) fn active_at(&mut self, now: Instant) {
        self.recall.active = Some(now);
    }

    /// True if the layer may rest at `now`: no tile shows it, and none has
    /// for [`REST_AFTER`], nor was it shown again within that time.
    pub(in crate::video) fn rests(&self, now: Instant) -> bool {
        self.is_empty()
            && self
                .recall
                .active
                .is_none_or(|t| now.saturating_duration_since(t) >= REST_AFTER)
    }
}

#[cfg(test)]
mod tests {
    use vitral_proto::Rect;

    use super::*;
    use crate::motion::TILE;

    const FRAME: Duration = Duration::from_micros(16_667);

    /// A block of 8 by 6 tiles: a change large enough to go as video.
    fn block() -> Vec<(u32, u32)> {
        (2..8).flat_map(|r| (2..10).map(move |c| (c, r))).collect()
    }

    #[test]
    fn a_large_region_is_never_held_exact() {
        let now = Instant::now();
        let mut t = Tiles::new(2560, 1280); // 80 by 40 tiles
        let region: Vec<(u32, u32)> = (0..15).flat_map(|r| (0..20).map(move |c| (c, r))).collect();
        for &(c, r) in &region {
            let i = (r * 80 + c) as usize;
            (t.recall.again[i], t.recall.left[i]) = (true, Some(now));
        }
        t.note_changes(&region, now);
        // A smaller one, its half held, stays exact.
        let small = region[..60].to_vec();
        assert!(t.recalled_components(vec![small], now).is_empty());
        // 300 tiles: it plays.
        assert_eq!(t.recalled_components(vec![region], now).len(), 300);
    }

    /// Frames 60 a second from `start` for `length`, the block changing when
    /// `changes` says so, the sender sending the exact pixels refilled at
    /// once. Returns, for each frame, whether the block's middle shows the
    /// video.
    fn run(
        t: &mut Tiles,
        start: Instant,
        length: Duration,
        changes: impl Fn(Duration) -> bool,
    ) -> Vec<bool> {
        let mut shown = Vec::new();
        let mut at = Duration::ZERO;
        while at < length {
            let touched = if changes(at) { block() } else { Vec::new() };
            let (_, exact) = t.follow(touched, start + at, true);
            for r in exact {
                t.outside(r);
            }
            shown.push(t.shown[(4 * t.columns + 5) as usize]);
            at += FRAME;
        }
        shown
    }

    /// How many times the block entered the video in `shown`.
    fn entries(shown: &[bool]) -> usize {
        let mut was = false;
        shown
            .iter()
            .filter(|&&is| !std::mem::replace(&mut was, is) && is)
            .count()
    }

    /// Every 300 ms, for one frame.
    fn every_300_ms(at: Duration) -> bool {
        at.as_millis() % 300 < 16
    }

    #[test]
    fn a_block_that_changes_at_intervals_stops_going_in_and_out_of_the_video() {
        let start = Instant::now();
        let mut t = Tiles::new(640, 480);
        let shown = run(&mut t, start, Duration::from_secs(4), every_300_ms);
        assert_eq!(entries(&shown), 2, "{shown:?}");
        // Once held exact, it stays exact while it changes at intervals.
        assert!(!shown[60..].contains(&true));
        assert!(t.is_empty());
    }

    #[test]
    fn a_block_held_exact_enters_again_once_it_keeps_changing() {
        let start = Instant::now();
        let mut t = Tiles::new(640, 480);
        run(&mut t, start, Duration::from_secs(2), every_300_ms);
        // A film starts there: changes every frame.
        let then = start + Duration::from_secs(2);
        let shown = run(&mut t, then, Duration::from_secs(1), |_| true);
        let first = shown.iter().position(|&s| s).expect("video");
        let after = FRAME * first as u32;
        assert!(
            after >= SUSTAINED - FRAME && after <= SUSTAINED + FRAME,
            "{after:?}"
        );
    }

    #[test]
    fn a_block_that_went_back_once_enters_the_video_again_at_once() {
        let start = Instant::now();
        let mut t = Tiles::new(640, 480);
        // A page shown as a tab opens, then a film that starts there.
        let shown = run(&mut t, start, Duration::from_millis(900), |at| {
            at < FRAME || at >= Duration::from_millis(600)
        });
        let film = (Duration::from_millis(600).as_micros() / FRAME.as_micros() + 1) as usize;
        assert!(!shown[film - 2], "back to exact before the film");
        assert!(shown[film], "{shown:?}");
    }

    #[test]
    fn a_block_still_for_a_while_is_forgotten() {
        let start = Instant::now();
        let mut t = Tiles::new(640, 480);
        run(&mut t, start, Duration::from_secs(2), every_300_ms);
        let then = start + Duration::from_secs(2) + RECALL;
        let shown = run(&mut t, then, Duration::from_millis(100), |at| at < FRAME);
        assert!(shown[0], "{shown:?}");
    }

    #[test]
    fn a_layer_rests_once_no_tile_showed_it_for_a_while() {
        let start = Instant::now();
        let mut t = Tiles::new(640, 480);
        assert!(t.rests(start));
        t.active_at(start);
        assert!(!t.rests(start + REST_AFTER - FRAME));
        assert!(t.rests(start + REST_AFTER));
        t.moved(&[(3, 3)], start + REST_AFTER);
        assert!(!t.rests(start + REST_AFTER * 5));
    }

    #[test]
    fn repeated_large_scrolls_or_page_switches_never_split_or_block_video() {
        let start = Instant::now();
        // 40 by 23 = 920 tiles; page is 648 tiles (> 25% of screen).
        let mut t = Tiles::new(1280, 720);
        let page: Vec<(u32, u32)> = (2..20).flat_map(|r| (2..38).map(move |c| (c, r))).collect();
        // Four separate scroll notches / page transitions, 350 ms apart, each
        // settling back to exact in between.
        let mut at = start;
        for notch in 0..4 {
            let (moved, _) = t.follow(page.clone(), at, true);
            assert!(moved, "notch {notch} must enter video on frame 1");
            assert!(
                page.iter()
                    .all(|&(c, r)| t.shown[(r * t.columns + c) as usize]),
                "notch {notch} must cover the whole page without checkerboard holes"
            );
            // Settle back to exact before the next notch (within RECALL = 1 s).
            for step in 1..=45 {
                let (_, exact) = t.follow(Vec::new(), at + FRAME * step, true);
                for r in exact {
                    t.outside(r);
                }
            }
            assert!(t.is_empty(), "settled after notch {notch}");
            at += Duration::from_millis(800);
        }
    }

    #[test]
    fn a_connected_change_is_never_split_into_checkerboard_tiles() {
        let start = Instant::now();
        // 40 by 23 = 920 tiles; make an 8x6 block oscillate into recall (48 tiles < 25%).
        let mut t = Tiles::new(1280, 720);
        run(&mut t, start, Duration::from_secs(2), every_300_ms);
        // A slightly wider connected change (18x6 = 108 tiles, still < 25%)
        // overlaps the recalled block with mostly fresh tiles: all tiles of
        // the connected region enter video together, with no Swiss-cheese hole.
        let wider: Vec<(u32, u32)> = (2..8).flat_map(|r| (2..20).map(move |c| (c, r))).collect();
        let then = start + Duration::from_secs(2) + Duration::from_millis(50);
        let (moved, _) = t.follow(wider.clone(), then, true);
        assert!(moved);
        assert!(
            wider
                .iter()
                .all(|&(c, r)| t.shown[(r * t.columns + c) as usize]),
            "connected change must not split into checkerboard video/exact tiles"
        );
    }

    #[test]
    fn change_overlapping_active_video_never_drops_or_uncovers_stale_tile() {
        let start = Instant::now();
        // 40 by 23 = 920 tiles. Put an 8x6 block into `held_exact`.
        let mut t = Tiles::new(1280, 720);
        run(&mut t, start, Duration::from_secs(2), every_300_ms);

        // Next to the recalled block, an active video tile `(10, 4)` has already
        // finished refilling (`stale == false, filling == 0`) while waiting for
        // its group (`(11, 4)` still stale) to leave video.
        let then = start + Duration::from_secs(2) + Duration::from_millis(50);
        let cols = t.columns;
        let idx = |c: u32, r: u32| (r * cols + c) as usize;
        let active = idx(10, 4);
        let peer = idx(11, 4);
        t.shown[active] = true;
        t.stale[active] = false;
        t.filling[active] = 0;
        t.moved[active] = Some(start);
        t.shown[peer] = true;
        t.stale[peer] = false;
        t.filling[peer] = 0;
        t.moved[peer] = Some(start);

        // A connected change covers the 48 `held_exact` tiles PLUS `active`
        // (48/49 > 50% held_exact, total < 25% of screen). Even when recall
        // holds the oscillating component exact, `active` (still covered by
        // video) must be invalidated and refilled before leaving video rather
        // than uncovering stale pixels underneath.
        let mut touched = block();
        touched.push((10, 4));
        let (moved, exact) = t.follow(touched, then, true);
        assert!(!moved, "oscillating component stays held exact");
        assert!(
            t.shown[active],
            "touched video tile must not leave video before its fresh refill goes"
        );
        let tile_rect = Rect::new(10 * TILE, 4 * TILE, TILE, TILE);
        assert!(
            exact
                .iter()
                .any(|&r| crate::motion::intersection(r, tile_rect) == Some(tile_rect)),
            "invalidated active tile must be queued for a fresh exact refill: {exact:?}"
        );
        assert_ne!(
            t.filling[active], 0,
            "active tile refill must stay in flight until sent via outside()"
        );
    }
}
