// SPDX-License-Identifier: AGPL-3.0-only
//! A whole screen that went to the video and stood still, over a slow
//! link: its exact pixels go below the video a band a frame, and a refill
//! that stalls behind that queue sends again only the rows still to go.

use std::time::{Duration, Instant};

use vitral_proto::Rect;

use super::Tiles;
use crate::motion::TILE;

/// What one run sent: the pixels of exact updates, in screens, and when
/// the last tile went back to exact.
#[derive(Debug)]
struct Run {
    screens: f64,
    cleared: Option<Duration>,
}

/// A tablet's 2560 by 1600 screen that all changed at once, then stood
/// still, at `fps` frames a second over a link that takes `rows` rows of
/// exact pixels a frame, from the top of what waits, as the bands go.
fn run(steady: bool, fps: u32, rows: u32) -> Run {
    let mut t = Tiles::new(2560, 1600);
    t.steady = steady;
    let screen = Rect::new(0, 0, 2560, 1600);
    let all: Vec<(u32, u32)> = (0..1600 / TILE)
        .flat_map(|r| (0..2560 / TILE).map(move |c| (c, r)))
        .collect();
    let start = Instant::now();
    let (mut waiting, mut sent, mut cleared) = (None::<Rect>, 0u64, None);
    let step = Duration::from_secs(1) / fps;
    let mut at = Duration::ZERO;
    while at <= Duration::from_secs(8) {
        let touched = if at.is_zero() {
            all.clone()
        } else {
            Vec::new()
        };
        let (_, exact) = t.follow(touched, start + at, waiting.is_some());
        for r in exact {
            waiting = Some(waiting.map_or(r, |w| w.union(r)));
        }
        if let Some(w) = waiting {
            let band = Rect::new(w.x, w.y, w.w, rows.min(w.h));
            sent += t.outside(band).iter().map(Rect::area).sum::<u64>();
            waiting = (band.h < w.h).then(|| Rect::new(w.x, w.y + band.h, w.w, w.h - band.h));
        }
        if cleared.is_none() && !at.is_zero() && t.is_empty() {
            cleared = Some(at);
        }
        at += step;
    }
    Run {
        screens: sent as f64 / screen.area() as f64,
        cleared,
    }
}

#[test]
fn a_stalled_refill_sends_again_only_the_rows_still_to_go() {
    let mut resent = false;
    for (fps, rows) in [(60, 40), (30, 40), (10, 100), (10, 60), (5, 100)] {
        let (before, after) = (run(false, fps, rows), run(true, fps, rows));
        resent |= before.screens > 1.0;
        eprintln!("{fps} frames/s, {rows} rows a frame: {before:?}, steady {after:?}");
        assert!(after.screens <= 1.0 + 1e-9, "{after:?}");
        assert!(after.screens <= before.screens);
        let (Some(was), Some(is)) = (before.cleared, after.cleared) else {
            panic!("the video stayed over the still screen: {before:?}, {after:?}");
        };
        assert!(
            is <= was,
            "{fps} frames/s, {rows} rows: {is:?} after {was:?}"
        );
    }
    assert!(resent, "rows already sent went again without `steady`");
}

#[test]
fn a_clipped_refill_sends_its_rows_still_to_go_again() {
    let start = Instant::now();
    let mut t = Tiles::new(64, 32);
    t.steady = true;
    t.moved(&[(0, 0), (1, 0)], start);
    let settled = start + super::SETTLE;
    assert_eq!(t.settle(settled), vec![Rect::new(0, 0, 64, 32)]);
    // Of the first tile, only the top 8 rows went whole, then a slice too
    // narrow; the second tile went whole.
    t.outside(Rect::new(0, 0, 32, 8));
    t.outside(Rect::new(0, 8, 16, 24));
    t.outside(Rect::new(32, 0, 32, 32));
    let retry = settled + super::refill::REFILL_RETRY;
    assert_eq!(t.settle(retry), vec![Rect::new(0, 8, 32, 24)]);
    t.outside(Rect::new(0, 8, 32, 24));
    t.settle(retry + Duration::from_millis(5));
    assert!(t.is_empty(), "back to exact once its last rows went");
}

/// What the device showed in [`watched`]: tile-frames that showed the
/// exact picture where its pixels had not gone yet, an old picture, and
/// when the last tile left the video.
#[derive(Debug)]
struct Shown {
    old: u32,
    cleared: Option<Duration>,
}

/// Marks, in `below`, the rows of each tile the exact `parts` sent.
fn went(parts: Vec<Rect>, below: &mut [u32]) {
    let columns = 2560 / TILE;
    for part in parts {
        for row in part.y / TILE..(part.y + part.h).div_ceil(TILE) {
            for column in part.x / TILE..(part.x + part.w).div_ceil(TILE) {
                let tile = Rect::new(column * TILE, row * TILE, TILE, TILE);
                if let Some(hit) = crate::motion::intersection(tile, part) {
                    below[(row * columns + column) as usize] |= super::rows(hit.y - tile.y, hit.h);
                }
            }
        }
    }
}

/// [`run`]'s screen over a link of `rows` rows a frame at 10 frames a
/// second, the black box asking every tile still under the video out of
/// it at 2 s (`screen::serve::watch`): what it releases goes first in the
/// next frames, within three quarters of a frame, from the top, as the
/// pace has it.
fn watched(steady: bool, rows: u32) -> Shown {
    let mut t = Tiles::new(2560, 1600);
    t.steady = steady;
    let count = ((2560 / TILE) * (1600 / TILE)) as usize;
    let all: Vec<(u32, u32)> = (0..1600 / TILE)
        .flat_map(|r| (0..2560 / TILE).map(move |c| (c, r)))
        .collect();
    // The rows of each tile whose exact pixels went since it changed.
    let mut below = vec![0u32; count];
    let start = Instant::now();
    let (mut waiting, mut first) = (None::<Rect>, Vec::<Rect>::new());
    let (mut old, mut cleared, mut asked) = (0, None, false);
    let mut at = Duration::ZERO;
    while at <= Duration::from_secs(8) {
        let now = start + at;
        let touched = if at.is_zero() {
            all.clone()
        } else {
            Vec::new()
        };
        let (_, exact) = t.follow(touched, now, waiting.is_some());
        for r in exact {
            waiting = Some(waiting.map_or(r, |w| w.union(r)));
        }
        if !asked && at >= Duration::from_secs(2) {
            asked = true;
            let away = t.away(now);
            let (left, queued) = t.release(Rect::new(0, 0, 2560, 1600), &away, now);
            first.extend(left.into_iter().chain(queued));
        }
        // What the black box found goes first, then bands, within the
        // frame's pixels; a band all below the video takes none.
        let mut room = rows * 2560;
        let mut share = room / 4 * 3;
        let mut later = Vec::new();
        for part in std::mem::take(&mut first) {
            let take = (share / part.w).min(part.h);
            share -= take * part.w;
            if take > 0 {
                let parts = t.outside(Rect::new(part.x, part.y, part.w, take));
                room -= parts.iter().map(Rect::area).sum::<u64>() as u32;
                went(parts, &mut below);
            }
            if take < part.h {
                later.push(Rect::new(part.x, part.y + take, part.w, part.h - take));
            }
        }
        first = later;
        while let Some(w) = waiting.filter(|w| room >= w.w * 8) {
            let band = Rect::new(w.x, w.y, w.w, (room / w.w).min(w.h));
            let parts = t.outside(band);
            room -= parts.iter().map(Rect::area).sum::<u64>() as u32;
            went(parts, &mut below);
            waiting = (band.h < w.h).then(|| Rect::new(w.x, w.y + band.h, w.w, w.h - band.h));
        }
        old += (0..count)
            .filter(|&i| !t.shown[i] && below[i] != u32::MAX)
            .count() as u32;
        if cleared.is_none() && !at.is_zero() && t.is_empty() {
            cleared = Some(at);
        }
        at += Duration::from_millis(100);
    }
    Shown { old, cleared }
}

#[test]
fn a_tile_the_black_box_asks_out_leaves_the_video_once_its_exact_pixels_went() {
    for rows in [40, 60] {
        let (before, after) = (watched(false, rows), watched(true, rows));
        eprintln!("{rows} rows a frame: {before:?}, steady {after:?}");
        assert!(before.old > 0, "the old picture showed: {before:?}");
        assert_eq!(after.old, 0, "{after:?}");
        assert!(after.cleared.is_some(), "the video left: {after:?}");
    }
}
