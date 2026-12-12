// SPDX-License-Identifier: AGPL-3.0-only
//! A film played in a browser window, then made smaller, then the window
//! minimized and restored: no tile shows the video long over a picture that
//! stands still.
//!
//! The black box's watch ([`crate::screen::serve`]) says where the video
//! shows over a still picture for two seconds; a device showed old pieces of
//! a page there. Here the same is measured frame by frame, tile by tile.
//! The tile beside what moves shows the video by design (`tiles::moved`), and
//! is left out of the measure.

use std::time::Duration;

use super::{serve, Look, Report, Run, FRAME};
use crate::motion::TILE;

/// The screen: a quarter of a phone's 2340 by 1080 virtual monitor, a tile
/// grid as fine.
const SIZE: (u32, u32) = (1170, 540);
/// The browser window, and the film playing in it, 25 pictures a second.
const WINDOW: (u32, u32, u32, u32) = (32, 64, 800, 448);
const FILM: (u32, u32, u32, u32) = (64, 96, 704, 480);
/// The film made smaller: its left part stands still, a page around it.
const SMALLER: (u32, u32, u32, u32) = (288, 96, 704, 480);
/// When the film gets smaller, when the window is minimized, and when it
/// is restored, the film playing again, in frames.
const SHRINKS: u32 = 120;
const CLOSES: u32 = 210;
const RESTORES: u32 = 300;
const FRAMES: u32 = 420;
/// The longest a tile may show the video over a still picture while the
/// film plays: a moment, not the two seconds the black box says.
const MOST: Duration = Duration::from_millis(300);
/// The same once the window is minimized: a large still area goes back to
/// exact at the pace of its exact pixels (`tiles::SETTLE`, `refill::REFILL`).
const MOST_CLOSED: Duration = Duration::from_millis(650);

fn inside((x0, y0, x1, y1): (u32, u32, u32, u32), x: u32, y: u32) -> bool {
    x >= x0 && x < x1 && y >= y0 && y < y1
}

/// The desktop, the window and its page, and the film's picture of frame `i`.
fn picture(i: u32, out: &mut [u32]) {
    let film = if i < SHRINKS { FILM } else { SMALLER };
    let shown = !(CLOSES..RESTORES).contains(&i);
    let shot = i * 25 / 60;
    for (p, px) in out.iter_mut().enumerate() {
        let (x, y) = (p as u32 % SIZE.0, p as u32 / SIZE.0);
        *px = if shown && inside(film, x, y) {
            let n =
                (x / 4).wrapping_mul(0x9e37_79b1) ^ (y / 4 + shot * 13).wrapping_mul(0x85eb_ca77);
            n >> 8 & 0x00ff_ffff
        } else if shown && inside(WINDOW, x, y) {
            if (x / 12 + y / 20) % 7 == 0 {
                0x0030_3030
            } else {
                0x00ff_ffff
            }
        } else {
            0x0010_4080 + (y / 8) * 0x0001_0100
        };
    }
}

/// Frames a tile beside one that changed shows the video, by design: the
/// one tile around what moves that what moves reaches next (`tiles::SETTLE`).
const BESIDE_FRAMES: usize = 9;

/// The longest any tile showed the video, in frames `from` to `to`, while its
/// picture stood still: since it last changed, or since the video came over
/// it, whichever is later. A tile next to one that changed within
/// [`BESIDE_FRAMES`] is beside what moves, and counts from then on. Returns
/// that time, and the tile (column, row) and frame where it was reached.
fn lingering(looks: &[Look], from: usize, to: usize) -> (Duration, (usize, usize), usize) {
    let tiles = looks[0].shown.len();
    let columns = SIZE.0.div_ceil(TILE) as usize;
    let rows = tiles / columns;
    let mut changed_at = vec![0usize; tiles];
    let (mut still_since, mut shown_since) = (vec![0usize; tiles], vec![None; tiles]);
    let mut most = (0, (0, 0), 0);
    for (f, look) in looks.iter().enumerate().take(to) {
        for t in 0..tiles {
            if look.changed[t] {
                changed_at[t] = f;
            }
        }
        for t in 0..tiles {
            let (c, r) = (t % columns, t / columns);
            let beside = (r.saturating_sub(1)..=(r + 1).min(rows - 1)).any(|nr| {
                (c.saturating_sub(1)..=(c + 1).min(columns - 1))
                    .any(|nc| f - changed_at[nr * columns + nc] <= BESIDE_FRAMES)
            });
            if beside {
                still_since[t] = f;
            }
            shown_since[t] = match (look.shown[t], shown_since[t]) {
                (false, _) => None,
                (true, None) => Some(f),
                (true, since) => since,
            };
            if let (true, Some(since)) = (f >= from, shown_since[t]) {
                let lingers = f - since.max(still_since[t]);
                if lingers > most.0 {
                    most = (lingers, (c, r), f + 1);
                }
            }
        }
    }
    (FRAME * most.0 as u32, most.1, most.2)
}

fn run() -> Report {
    let run = Run {
        size: SIZE,
        frames: FRAMES,
        picture: &picture,
        finger: &|_| None,
    };
    serve(&run, true)
}

#[test]
fn no_tile_shows_the_video_long_over_a_still_picture() {
    let report = run();
    let looks = &report.looks;
    let columns = SIZE.0.div_ceil(TILE) as usize;
    // A tile of the film, before and after it got smaller.
    let film_tile = (SMALLER.1 / TILE + 4) as usize * columns + (SMALLER.0 / TILE + 4) as usize;
    // Looks start at frame 1.
    let at = |frame: u32| frame as usize - 1;
    assert!(
        looks[at(SHRINKS) - 1].shown[film_tile],
        "the film plays as video"
    );
    let playing = lingering(looks, 0, at(CLOSES));
    assert!(playing.0 <= MOST, "while the film plays: {playing:?}");
    let closed = lingering(looks, at(CLOSES), at(RESTORES));
    assert!(closed.0 <= MOST_CLOSED, "once minimized: {closed:?}");
    assert!(
        looks[at(RESTORES) - 1].shown.iter().all(|&s| !s),
        "back to exact before the window is restored"
    );
    let restored = lingering(looks, at(RESTORES), looks.len());
    assert!(restored.0 <= MOST, "once restored: {restored:?}");
    assert!(
        looks[looks.len() - 1].shown[film_tile],
        "the film plays again"
    );
}
