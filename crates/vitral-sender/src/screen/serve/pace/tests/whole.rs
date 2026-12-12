// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super::super::whole`]: a phone's page scrolled for two
//! seconds, its frames sent over a link of a given rate as flow control lets
//! them go, in bands or whole. Run `cargo test -p vitral-sender
//! --all-features -- --ignored --nocapture whole_numbers` for the figures.

use std::time::Duration;

use super::*;

/// A phone's screen, and the page that scrolls on it, below a bar.
const SIZE: (u32, u32) = (2340, 1080);
const PAGE: Rect = Rect::new(64, 64, 2276, 1016);
/// What a pixel of the page costs, in bytes, as [`FIRST_COST`].
const COST: f64 = 0.5;
/// The screen's pictures, 60 a second, for two seconds.
const PICTURE_US: u64 = 16_667;
const SCROLL_US: u64 = 2_000_000;
const ROUND_TRIP_US: u64 = 6_000;

/// What the device showed.
#[derive(Debug)]
struct Seen {
    /// The longest a row of the page showed a picture older than the
    /// screen's.
    stalest: Duration,
    /// Frames shown, and those that showed rows of different pictures.
    frames: u32,
    mixed: u32,
    /// From the end of the scroll until every row showed the last picture.
    caught_up: Duration,
}

/// A frame on its way: when it arrives and is acknowledged, and the
/// picture each row of the page it carries shows.
struct OnWay {
    arrives: u64,
    acked: u64,
    bytes: usize,
    rows: Vec<(u32, u32)>,
}

/// Serves the scrolled page over a link of `mbit` Mbit/s, whole or in
/// bands, the finger at row 600.
fn scroll(whole: bool, mbit: f64) -> Seen {
    let rate = mbit * 1e6 / 8.0;
    let budget = (rate / 60.0) as usize;
    let mut pace = Pace::default();
    pace.coded((1_000_000.0 * COST) as usize, 1_000_000);
    pace.input(&Message::Touch {
        output: 0,
        id: 1,
        phase: vitral_proto::touch::MOVE,
        x: 600,
        y: 600,
        size: 0,
    });
    let pictures = (SCROLL_US / PICTURE_US) as u32;
    let mut shown = vec![0u32; PAGE.h as usize];
    let mut on_way: Vec<OnWay> = Vec::new();
    let (mut unsent, mut picture, mut link_free) = (Changed::Nothing, 0u32, 0u64);
    let mut seen = Seen {
        stalest: Duration::ZERO,
        frames: 0,
        mixed: 0,
        caught_up: Duration::MAX,
    };
    for t in (0..10_000_000u64).step_by(1000) {
        if picture < pictures && t >= u64::from(picture) * PICTURE_US {
            picture += 1;
            unsent = unsent.and(Changed::Area(PAGE));
        }
        // Frames that arrived are shown; those acknowledged free the link.
        for f in on_way
            .iter_mut()
            .filter(|f| f.arrives <= t && !f.rows.is_empty())
        {
            for &(y, p) in &f.rows {
                shown[(y - PAGE.y) as usize] = p;
            }
            f.rows.clear();
            seen.frames += 1;
            let (low, high) = (shown.iter().min(), shown.iter().max());
            seen.mixed += u32::from(low != high);
        }
        on_way.retain(|f| f.acked > t);
        // The longest a row has shown an older picture than the screen's.
        for &p in shown.iter().step_by(8) {
            if p < picture {
                let since = u64::from(p) * PICTURE_US;
                seen.stalest = seen.stalest.max(Duration::from_micros(t - since));
            }
        }
        if picture == pictures && shown.iter().all(|&p| p == pictures) {
            seen.caught_up = Duration::from_micros(t.saturating_sub(SCROLL_US));
            break;
        }
        // Flow control: two frames, or more within 96 KB, and at most
        // 256 KB queued here; a large whole frame goes alone.
        let bytes: usize = on_way.iter().map(|f| f.bytes).sum();
        let room = on_way.len() < 2 || bytes < 96 * 1024;
        pace.set_whole(whole.then_some((rate * WITHIN.as_secs_f64()) as usize));
        let large = whole && pace.paced(unsent, Some(SIZE), budget);
        let queued = link_free.saturating_sub(t) as f64 * rate / 1e6;
        if !room || (large && !on_way.is_empty()) || queued > 256.0 * 1024.0 {
            continue;
        }
        let frame = pace.frame(unsent, Some(SIZE), budget, None, |r| vec![r]);
        unsent = frame.later;
        let parts = frame.first.iter().chain(frame.parts.iter().flatten());
        let mut rows = Vec::new();
        for part in parts.filter_map(|r| intersection(*r, PAGE)) {
            rows.extend((part.y..part.y + part.h).map(|y| (y, picture)));
        }
        if rows.is_empty() {
            continue;
        }
        let bytes = (rows.len() as f64 * f64::from(PAGE.w) * COST) as usize;
        link_free = link_free.max(t) + (bytes as f64 / rate * 1e6) as u64;
        on_way.push(OnWay {
            arrives: link_free + ROUND_TRIP_US / 2,
            acked: link_free + ROUND_TRIP_US,
            bytes,
            rows,
        });
    }
    seen
}

#[test]
fn a_page_scrolled_without_video_shows_whole_and_never_old_for_long() {
    for mbit in [40.0, 20.0, 12.0] {
        let whole = scroll(true, mbit);
        // Every frame shows one picture of the page. A row is never older
        // than two frames: the one on its way, and the one it waits for.
        let frame = Duration::from_secs_f64(PAGE.area() as f64 * COST / (mbit * 1e6 / 8.0));
        let most = frame * 2 + Duration::from_millis(50);
        assert_eq!(whole.mixed, 0, "{mbit} Mbit/s: {whole:?}");
        assert!(whole.stalest < most, "{mbit}: {whole:?}");
        assert!(whole.caught_up < most, "{mbit}: {whole:?}");
    }
    // In bands, most frames show rows of different pictures.
    let bands = scroll(false, 40.0);
    assert!(bands.mixed * 2 > bands.frames, "{bands:?}");
}

#[test]
fn a_change_larger_than_a_frame_may_take_goes_in_sweeps_from_the_top() {
    // Over 6 Mbit/s, the page takes more than the second a frame may take:
    // a sweep of two bands, each row at most two sweeps old.
    let seen = scroll(true, 6.0);
    assert!(seen.mixed > 0, "{seen:?}");
    assert!(seen.stalest < Duration::from_millis(4500), "{seen:?}");
    let mut pace = Pace::default();
    pace.set_whole(Some(600_000));
    let page = Changed::Area(PAGE);
    let first = pace.frame(page, Some(SIZE), 10_000, None, |r| vec![r]);
    let Changed::Area(band) = first.now else {
        panic!("{first:?}");
    };
    assert_eq!((band.y, band.w), (PAGE.y, PAGE.w));
    assert!(band.h < PAGE.h);
    assert_eq!(first.later, Changed::Nothing);
    assert!(!pace.idle());
    // The rest of the sweep, though the page changed again meanwhile.
    let second = pace.frame(page, Some(SIZE), 10_000, None, |r| vec![r]);
    let Changed::Area(rest) = second.now else {
        panic!("{second:?}");
    };
    assert_eq!(rest.y, band.y + band.h);
    // Then all of what changed meanwhile, as the next sweep.
    let third = pace.frame(Changed::Nothing, Some(SIZE), 10_000, None, |r| vec![r]);
    assert_eq!(third.now, Changed::Area(band));
    // Back to bands, what the sweep left still waits.
    pace.set_whole(None);
    assert!(!pace.idle());
}

#[test]
#[ignore]
fn whole_numbers() {
    for mbit in [40.0, 20.0, 10.0, 6.0] {
        for whole in [false, true] {
            let s = scroll(whole, mbit);
            println!(
                "{mbit:>4} Mbit/s {:>6}: longest stale {:>5} ms, {:>3} frames, {:>3} mixed, \
                 caught up {} ms after",
                if whole { "whole" } else { "bands" },
                s.stalest.as_millis(),
                s.frames,
                s.mixed,
                s.caught_up.as_millis(),
            );
        }
    }
}
