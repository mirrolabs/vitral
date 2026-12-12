// SPDX-License-Identifier: AGPL-3.0-only
//! A web page with small animations at intervals, as a browser shows one:
//! a banner whose two ends repaint together every 150 to 600 ms, two small
//! elements that blink apart, a tab opened and closed, a page scrolled, and
//! a video that plays for a second and a half; then everything stands
//! still. What moves at intervals must not enter and leave the video every
//! few hundred milliseconds, its sharpness flickering, while the video
//! still goes as video at once and what stands still at the end goes back
//! to exact soon.

use std::time::Duration;

use super::{serve, Report, Run, FRAME};
use crate::motion::TILE;

/// The frames of the first three seconds, when only the animations move.
const ALONE: u32 = 180;
/// When the tab opens and closes, and the page scrolls.
const TAB_OPEN: u32 = ALONE;
const TAB_CLOSE: u32 = 300;
const SCROLL: std::ops::Range<u32> = 240..270;
/// When the video plays; everything stands still from its end.
const VIDEO: std::ops::Range<u32> = 360..450;
/// The frames of a run: 9 s.
const FRAMES: u32 = 540;
/// The intervals, in frames, between the banner's repaints: 150, 300, 450,
/// 600 and 200 ms, over and over.
const BANNER_EVERY: [u32; 5] = [9, 18, 27, 36, 12];

/// The page's layout on a screen of `w` by `h`.
struct Layout {
    w: u32,
    banner: (u32, u32),
    content: u32,
    video: (u32, u32, u32, u32),
}

impl Layout {
    fn new((w, h): (u32, u32)) -> Self {
        Self {
            w,
            banner: (h / 8, h / 8 + h * 3 / 16),
            content: h / 8 + h * 3 / 16,
            video: (w / 2, h / 2, w / 3, h / 3),
        }
    }
}

/// How many times the banner repainted by frame `i`.
fn banner_ticks(i: u32) -> u32 {
    let (mut at, mut ticks) = (0, 0);
    for every in BANNER_EVERY.iter().cycle() {
        at += every;
        if at > i.min(VIDEO.end - 1) {
            return ticks;
        }
        ticks += 1;
    }
    ticks
}

/// A bit of text: dark strokes on white.
fn text(x: u32, y: u32, seed: u32) -> u32 {
    let (line, within) = (y / 24, y % 24);
    let word = (x / 9).wrapping_mul(0x2545_f491) ^ line.wrapping_mul(0x9e37_79b9) ^ seed;
    let glyph = within > 5 && within < 18 && x % 9 < 7 && (word >> 7) % 5 != 0;
    if glyph && (x ^ y ^ seed) % 3 == 0 {
        0x0020_2020
    } else {
        0x00ff_ffff
    }
}

/// A photograph: smooth gradients with fine grain.
fn photo(x: u32, y: u32) -> u32 {
    let grain = (x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77)).rotate_left(13);
    let n = (grain ^ (grain >> 15)) & 0x0f;
    let (r, g, b) = (
        (x / 5 + n) & 0xff,
        (y / 3 + 2 * n) & 0xff,
        ((x + y) / 7 + n) & 0xff,
    );
    (r << 16) | (g << 8) | b
}

/// An element that repaints: its `phase`th picture.
fn blink(x: u32, y: u32, phase: u32) -> u32 {
    let n = (x / 4).wrapping_mul(0x9e37_79b1) ^ (y / 4).wrapping_mul(0x85eb_ca77);
    let v = (n ^ phase.wrapping_mul(0x27d4_eb2d)).rotate_left(7) & 0xff;
    (v << 16) | ((255 - v) << 8) | 0x80
}

/// Noise, a film's picture `i`.
fn film(x: u32, y: u32, i: u32) -> u32 {
    let n =
        (x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77) ^ i.wrapping_mul(0x27d4_eb2d))
            .rotate_left(11);
    n & 0x00ff_ffff
}

/// The page at frame `i`.
fn page(size: (u32, u32)) -> impl Fn(u32, &mut [u32]) {
    let l = Layout::new(size);
    move |i, out| {
        let tab = (TAB_OPEN..TAB_CLOSE).contains(&i);
        let offset = 8 * i
            .clamp(SCROLL.start, SCROLL.end)
            .saturating_sub(SCROLL.start);
        let animating = i < VIDEO.end;
        let banner = banner_ticks(i);
        let spot =
            |x0: u32, y0: u32, x: u32, y: u32| x >= x0 && x < x0 + 40 && y >= y0 && y < y0 + 40;
        let (a, b) = ((l.w / 4, l.content + 48), (64, l.content + 8));
        let (vx, vy, vw, vh) = l.video;
        for (p, px) in out.iter_mut().enumerate() {
            let (x, y) = (p as u32 % l.w, p as u32 / l.w);
            let in_banner = y >= l.banner.0 + 8 && y < l.banner.1 - 8;
            let ends = (16..80).contains(&x) || x + 96 >= l.w && x + 32 < l.w;
            *px = if in_banner && ends {
                blink(x, y, banner)
            } else if y < l.content {
                text(x, y, 1)
            } else if spot(a.0, a.1, x, y) {
                blink(x, y, if animating { i / 15 } else { VIDEO.end / 15 })
            } else if spot(b.0, b.1, x, y) {
                blink(x, y, if animating { i / 24 } else { VIDEO.end / 24 })
            } else if VIDEO.contains(&i) && x >= vx && x < vx + vw && y >= vy && y < vy + vh {
                film(x, y, i)
            } else if tab {
                photo(x, y)
            } else {
                text(x, y + offset, 0)
            };
        }
    }
}

/// What a run's tiles did.
#[derive(Debug)]
pub(super) struct Figures {
    /// Tiles that went into or out of the video, a second, while only the
    /// animations moved, and while anything moved; and those that went
    /// back into it within a second of leaving.
    pub alone_toggles: f64,
    pub tile_toggles: f64,
    /// The same, in the last second before the tab opens.
    pub steady_toggles: f64,
    pub returns: f64,
    /// Times the layer showed or hid, a second, while only the animations
    /// moved, and while anything moved.
    pub alone_layer_toggles: f64,
    pub layer_toggles: f64,
    /// Rows the receiver was told to copy, as the page scrolled.
    pub copies: u32,
    /// From the film's first picture until all its tiles show the video.
    pub to_video: Option<Duration>,
    /// From the last change until no tile shows the video.
    pub to_exact: Option<Duration>,
    /// The longest the video showed over a tile whose pixels stood still,
    /// while things moved.
    pub lingered: Duration,
}

/// The figures of `report`, a run on a screen of `size`.
pub(super) fn figures(report: &Report, size: (u32, u32)) -> Figures {
    let l = Layout::new(size);
    let columns = size.0.div_ceil(TILE);
    // `looks[k]` is frame `k + 1`.
    let looks = &report.looks;
    let moving = (VIDEO.end - 1) as usize;
    let seconds = FRAME.as_secs_f64() * moving as f64;
    let tiles = looks[0].shown.len();
    let (mut toggles, mut returns, mut layer) = (0u32, 0u32, 0u32);
    let (mut alone, mut alone_layer, mut steady) = (0, 0, 0);
    let mut left: Vec<Option<usize>> = vec![None; tiles];
    let mut still: Vec<usize> = vec![0; tiles];
    let mut lingered = 0;
    let rows = tiles / columns as usize;
    for k in 1..moving {
        if k + 61 == ALONE as usize {
            steady = toggles;
        }
        if k + 1 == ALONE as usize {
            (alone, alone_layer, steady) = (toggles, layer, toggles - steady);
        }
        let (was, is) = (&looks[k - 1], &looks[k]);
        layer += u32::from(was.hidden != is.hidden);
        for t in 0..tiles {
            still[t] = if !is.shown[t] || near(&is.changed, t, columns as usize, rows) {
                0
            } else {
                still[t] + 1
            };
            if is.shown[t] {
                lingered = lingered.max(still[t]);
            }
            if was.shown[t] == is.shown[t] {
                continue;
            }
            toggles += 1;
            if was.shown[t] {
                left[t] = Some(k);
            } else if left[t].is_some_and(|at| k - at <= 60) {
                returns += 1;
            }
        }
    }
    let (vx, vy, vw, vh) = l.video;
    let film: Vec<usize> = (vy.div_ceil(TILE)..(vy + vh) / TILE)
        .flat_map(|r| {
            (vx.div_ceil(TILE)..(vx + vw) / TILE).map(move |c| (r * columns + c) as usize)
        })
        .collect();
    let first = VIDEO.start as usize - 1;
    let to_video = (first..VIDEO.end as usize - 1)
        .find(|&k| film.iter().all(|&t| looks[k].shown[t]))
        .map(|k| FRAME * (k - first) as u32);
    let last = VIDEO.end as usize - 2;
    let to_exact = (last..looks.len())
        .find(|&k| !looks[k].shown.contains(&true))
        .map(|k| FRAME * (k - last) as u32);
    let alone_seconds = FRAME.as_secs_f64() * f64::from(ALONE - 1);
    Figures {
        alone_toggles: f64::from(alone) / alone_seconds,
        tile_toggles: f64::from(toggles) / seconds,
        steady_toggles: f64::from(steady) / (FRAME.as_secs_f64() * 60.0),
        returns: f64::from(returns) / seconds,
        alone_layer_toggles: f64::from(alone_layer) / alone_seconds,
        layer_toggles: f64::from(layer) / seconds,
        copies: report.copies,
        to_video,
        to_exact,
        lingered: FRAME * lingered as u32,
    }
}

/// True if tile `t` or one next to it is set in `tiles`, a grid `columns`
/// wide and `rows` high.
fn near(tiles: &[bool], t: usize, columns: usize, rows: usize) -> bool {
    let (c, r) = (t % columns, t / columns);
    (r.saturating_sub(1)..=(r + 1).min(rows - 1)).any(|nr| {
        (c.saturating_sub(1)..=(c + 1).min(columns - 1)).any(|nc| tiles[nr * columns + nc])
    })
}

/// Serves the page on a screen of `size`.
pub(super) fn run(size: (u32, u32)) -> Figures {
    let picture = page(size);
    let run = Run {
        size,
        frames: FRAMES,
        picture: &picture,
        finger: &|_| None,
    };
    figures(&serve(&run, true), size)
}

#[test]
fn small_animations_at_intervals_do_not_flicker_in_and_out_of_the_video() {
    let f = run((800, 600));
    // Once the banner went in and out of the video twice, it stays exact
    // while it repaints at intervals, and so does the layer.
    assert_eq!(f.steady_toggles, 0.0, "{f:?}");
    assert_eq!(f.alone_layer_toggles, 0.0, "{f:?}");
    assert!(f.returns < 200.0, "{f:?}");
    // The film goes as video from its first picture, and all goes back to
    // exact soon once still.
    assert_eq!(f.to_video, Some(Duration::ZERO), "{f:?}");
    assert!(
        f.to_exact.is_some_and(|d| d < Duration::from_millis(500)),
        "{f:?}"
    );
    assert!(f.lingered < Duration::from_secs(1), "{f:?}");
}

/// The figures for the pull request, at 1920 by 1080.
#[test]
#[ignore = "slow: run with --release -- --ignored --nocapture field_numbers"]
fn field_numbers() {
    let f = run((1920, 1080));
    let ms =
        |d: Option<Duration>| d.map_or("never".to_owned(), |d| format!("{} ms", d.as_millis()));
    println!(
        "tiles in or out of the video a second: {:.0} over the first 3 s, {:.0} in the third, \
         {:.0} while anything moved, {:.0} of them back in within 1 s; layer shown or hidden \
         a second: {:.2} over the first 3 s, {:.2} while anything moved; {} rows copied; \
         film to video {}; still to exact {}; video over a still tile at most {} ms",
        f.alone_toggles,
        f.steady_toggles,
        f.tile_toggles,
        f.returns,
        f.alone_layer_toggles,
        f.layer_toggles,
        f.copies,
        ms(f.to_video),
        ms(f.to_exact),
        f.lingered.as_millis()
    );
}
