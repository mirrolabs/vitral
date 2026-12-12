// SPDX-License-Identifier: AGPL-3.0-only
//! Which tiles of a steady layer show the video while something plays
//! ([`super::super::VideoSettings::steady`]).
//!
//! Inside a film, a dark part, a letterbox's edge or what the player's
//! controls cover stands still for a few hundred milliseconds now and then,
//! longer than [`super::CARVE`]: its tiles went back to exact apart from
//! the rest of the film, and entered the video again with its next change.
//! The video's picture, softer and a shade off, and the exact one took
//! turns there, and a tablet showed faint squares in the film's own tones.
//! While a region of the video where a film plays still moves
//! ([`super::film`]), its tiles within the box of what changed in it during
//! [`PLAYS`] stay in the video; the region goes back to exact whole once
//! all of it is still. Those tiles are coded anyway: the encoder codes the
//! whole layer.
//!
//! A tile beside what moves, which did not change during [`PLAYS`] itself,
//! stays out of the video ([`Tiles::still_beside`]).

use std::time::{Duration, Instant};

use super::Tiles;

/// How long a tile's last change keeps it in the box of a region that
/// still moves: longer than a film's still moments and a player's hover.
pub(super) const PLAYS: Duration = Duration::from_secs(3);

impl Tiles {
    /// True if tile `i`, beside one that moved at `now`, stays out of the
    /// video: a steady layer's tile that did not change during [`PLAYS`].
    /// Still icons beside a menu's animation, or a page around a film,
    /// showed the video's picture, a shade off, for as long as it moved.
    pub(super) fn still_beside(&self, i: usize, now: Instant) -> bool {
        self.steady && self.touched[i].is_none_or(|t| now.saturating_duration_since(t) >= PLAYS)
    }

    /// For each tile, whether it stays in the video at `now`: none but for a
    /// steady layer, whose tiles within the box of what changed during
    /// [`PLAYS`] stay in a region that still moves and where a film plays
    /// ([`super::film`]). A tile of a window that animates never stays.
    pub(super) fn kept(&self, now: Instant) -> Vec<bool> {
        let mut kept = vec![false; self.shown.len()];
        if !self.steady {
            return kept;
        }
        let within = |at: Option<Instant>, d: Duration| {
            at.is_some_and(|t| now.saturating_duration_since(t) < d)
        };
        let film = self.films(now);
        let columns = self.columns as usize;
        for region in self.regions() {
            let plays = region.first().is_some_and(|&i| film[i]);
            if !plays || region.iter().all(|&i| self.still(i, now)) {
                continue;
            }
            let played = region.iter().filter(|&&i| within(self.touched[i], PLAYS));
            let Some((c0, r0, c1, r1)) = played.fold(None, |b, &i| {
                let (c, r) = (i % columns, i / columns);
                Some(b.map_or((c, r, c, r), |(c0, r0, c1, r1)| {
                    (c.min(c0), r.min(r0), c.max(c1), r.max(r1))
                }))
            }) else {
                continue;
            };
            for &i in &region {
                let (c, r) = (i % columns, i / columns);
                let boxed = (c0..=c1).contains(&c) && (r0..=r1).contains(&r);
                kept[i] = boxed && !self.recall.eager[i];
            }
        }
        kept
    }
}

#[cfg(test)]
mod tests {
    use vitral_proto::Rect;

    use super::super::film::FILM_AFTER;
    use super::*;
    use crate::windows_map::Fence;

    /// Past [`FILM_AFTER`], the time for the film's still top to come back
    /// once more.
    const PLAYING_SLACK: Duration = Duration::from_millis(700);

    /// A window of 12 by 8 tiles from (4, 4), on a layer of 40 by 25.
    fn window() -> Vec<(u32, u32)> {
        (4..12).flat_map(|r| (4..16).map(move |c| (c, r))).collect()
    }

    /// Whether a tile of [`window`] is kept after it changed whole in each
    /// picture for `played`, then only a caret in it blinked for a moment.
    fn kept_after(t: &mut Tiles, played: Duration) -> bool {
        let start = Instant::now();
        let frame = Duration::from_millis(16);
        let mut at = Duration::ZERO;
        while at < played {
            t.follow(window(), start + at, true);
            at += frame;
        }
        let caret = vec![(6, 6)];
        t.follow(caret, start + at + frame, true);
        t.kept(start + at + frame * 2)[5 * 40 + 8]
    }

    #[test]
    fn a_window_s_animation_is_not_kept_in_the_video_but_a_film_is() {
        // Without a window list: 200 ms of animation, then a caret.
        let mut t = Tiles::new(1280, 800);
        t.steady = true;
        assert!(!kept_after(&mut t, Duration::from_millis(200)));
        // A film that played for two seconds, then a still moment.
        let mut t = Tiles::new(1280, 800);
        t.steady = true;
        assert!(kept_after(&mut t, Duration::from_secs(2)));
    }

    #[test]
    fn with_a_window_list_only_a_window_that_plays_steadily_is_kept() {
        let owner = |plays: bool| {
            let fence = Fence::new(vec![0; 40 * 25], vec![true; 40 * 25]);
            fence.playing(vec![plays; 40 * 25])
        };
        // Two seconds of changes in a window the list does not say plays
        // steadily: an animation, however long.
        let mut t = Tiles::new(1280, 800);
        (t.steady, t.fence) = (true, owner(false));
        assert!(!kept_after(&mut t, Duration::from_secs(2)));
        let mut t = Tiles::new(1280, 800);
        (t.steady, t.fence) = (true, owner(true));
        assert!(kept_after(&mut t, Duration::from_millis(200)));
        // A tile of a window that animates over the film is never kept.
        t.animate(&[(8, 5)]);
        let now = Instant::now() + Duration::from_secs(1);
        t.follow(window(), now, true);
        assert!(!t.kept(now)[5 * 40 + 8]);
    }

    /// How many times tiles of `film` (columns, rows) left the video or
    /// entered it again, once it had played for [`FILM_AFTER`], over 6 s of a film at 30 pictures
    /// a second whose top three rows change only every 600 ms, while a
    /// pointer of 2 by 2 tiles crosses it, for a layer `steady` or not; and
    /// the pixels of exact updates sent below or beside the video.
    fn flips(steady: bool, film: (u32, u32)) -> (u32, u64) {
        let mut t = Tiles::new(1280, 800);
        t.steady = steady;
        let (columns, rows) = film;
        let start = Instant::now();
        let frame = Duration::from_millis(33);
        let (mut flips, mut before): (u32, Option<Vec<bool>>) = (0, None);
        let mut exact_pixels = 0;
        for n in 0..180u32 {
            let at = frame * n;
            let dark = n % 18 == 0;
            let mut touched: Vec<(u32, u32)> = (0..rows)
                .filter(|&r| r >= 3 || dark)
                .flat_map(|r| (0..columns).map(move |c| (c + 4, r + 4)))
                .collect();
            let x = 2 + n / 6;
            touched.extend([(x, 8), (x + 1, 8), (x, 9), (x + 1, 9)]);
            let (_, exact) = t.follow(touched, start + at, true);
            for r in exact {
                exact_pixels += t.outside(r).iter().map(Rect::area).sum::<u64>();
            }
            let inside: Vec<bool> = (0..rows)
                .flat_map(|r| (0..columns).map(move |c| ((r + 4) * 40 + c + 4) as usize))
                .map(|i| t.shown[i])
                .collect();
            if let Some(was) = &before {
                flips += was.iter().zip(&inside).filter(|(a, b)| a != b).count() as u32;
            }
            if frame * n >= FILM_AFTER + PLAYING_SLACK {
                before = Some(inside);
            }
        }
        (flips, exact_pixels)
    }

    #[test]
    fn a_still_part_of_a_playing_film_stays_in_the_video() {
        let film = (24, 14);
        let (before, after) = (flips(false, film), flips(true, film));
        eprintln!("tiles that flipped, exact pixels: {before:?}, steady {after:?}");
        assert!(
            before.0 > 0,
            "the film's top went back to exact and came again"
        );
        assert_eq!(after.0, 0);
        assert!(after.1 <= before.1, "no more exact pixels go");
    }

    #[test]
    fn a_film_that_stops_goes_back_to_exact_whole() {
        let start = Instant::now();
        let mut t = Tiles::new(640, 480);
        t.steady = true;
        let film: Vec<(u32, u32)> = (2..8).flat_map(|r| (2..12).map(move |c| (c, r))).collect();
        let frame = Duration::from_millis(33);
        let mut at = Duration::ZERO;
        for _ in 0..30 {
            t.follow(film.clone(), start + at, true);
            at += frame;
        }
        assert!(!t.is_empty());
        // Paused: all of it goes below the video, then back to exact.
        for _ in 0..90 {
            let (_, exact) = t.follow(Vec::new(), start + at, true);
            for r in exact {
                t.outside(r);
            }
            at += frame;
        }
        assert!(t.is_empty(), "the paused film went back to exact");
    }
}
