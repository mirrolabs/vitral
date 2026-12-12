// SPDX-License-Identifier: AGPL-3.0-only
//! A window minimized on a phone's screen, just above its taskbar: the
//! window's place goes as video while it shrinks, and its exact pixels, a
//! photograph of a desktop, go below the video in bands once it left.
//! Meanwhile the strip of the taskbar and of the shadow above it, which
//! the windows keep out of the video, changes: the device shows it within
//! a frame, not once the bands came down to it. So does a strip that
//! changes while a page shown exactly goes in bands.

#![cfg(test)]

use std::time::Duration;

use vitral_proto::{touch, Message, Rect};

use super::link::Wire;
use super::{run, Picture, Script, Setup, Times};

/// A phone's virtual monitor, the window, and the strip below it: the
/// shadow of the window's edge and the taskbar.
const SIZE: (u32, u32) = (2340, 1080);
const WINDOW: Rect = Rect::new(0, 64, 2272, 896);
const STRIP: Rect = Rect::new(0, 960, 2340, 120);
/// A picture a sixtieth of a second.
const PICTURE: Duration = Duration::from_micros(16_667);
/// When the finger taps, and how long the window takes to shrink.
const TAP: Duration = Duration::from_millis(100);
const SHRINKS: Duration = Duration::from_millis(250);

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// A tap at row `y`: on the window's button at its top right, or on its
/// page.
fn tap(y: i32) -> Vec<(Duration, Message)> {
    let touch = |phase| Message::Touch {
        output: 0,
        id: 1,
        phase,
        x: 2200,
        y,
        size: 0,
    };
    vec![(TAP, touch(touch::DOWN)), (TAP + ms(20), touch(touch::UP))]
}

/// The strip changes at `at`: that picture is watched.
fn strip(at: Duration) -> Picture {
    Picture {
        at,
        changed: vec![STRIP],
        watched: true,
        ..Default::default()
    }
}

/// The window minimized: it shrinks for [`SHRINKS`], a picture each
/// sixtieth of a second, and the strip changes `after` its last picture.
fn minimized(after: Duration) -> Script {
    let mut pictures = Vec::new();
    let mut at = TAP + ms(30);
    while at < TAP + ms(30) + SHRINKS {
        pictures.push(Picture {
            at,
            changed: vec![WINDOW],
            scene: pictures.is_empty(),
            ..Default::default()
        });
        at += PICTURE;
    }
    pictures.push(strip(at + after));
    Script {
        size: SIZE,
        pictures,
        inputs: tap(80),
        end: at + after + ms(2500),
        exact: Some(STRIP),
    }
}

/// A page shown in the window, exactly, in one picture; the strip changes
/// two pictures later, while the page goes in bands.
fn page_shown() -> Script {
    let shown = TAP + ms(50);
    let page = Picture {
        at: shown,
        changed: vec![WINDOW],
        ..Default::default()
    };
    Script {
        size: SIZE,
        pictures: vec![page, strip(shown + 2 * PICTURE)],
        inputs: tap(500),
        end: shown + ms(2500),
        exact: Some(STRIP),
    }
}

/// How long the strip's picture took to show, served at `per_pixel` bytes
/// an exact pixel.
fn served(script: &Script, per_pixel: f64) -> Times {
    let setup = Setup {
        fps: 60,
        wire: Wire::calm(),
        per_pixel,
        steady: false,
    };
    let report = run(script, setup);
    report.watched.first().copied().unwrap_or_default()
}

/// How long the link takes to carry the strip by itself.
fn on_link(per_pixel: f64) -> Duration {
    let bytes = STRIP.area() as f64 * per_pixel;
    Duration::from_secs_f64(bytes / Wire::calm().bytes_per_second)
}

#[test]
fn the_strip_below_a_minimized_window_shows_within_a_frame() {
    // A desktop's photograph costs 2.5 bytes a pixel: its bands took the
    // strip 0.8 s. Flat colours cost a tenth of that.
    for per_pixel in [0.25, 2.5] {
        for after in [ms(20), ms(250)] {
            let t = served(&minimized(after), per_pixel);
            let within = on_link(per_pixel) + 2 * PICTURE;
            assert!(
                t.whole.is_some_and(|w| w <= within),
                "{per_pixel} B/px, {after:?} after: {t:?}"
            );
            assert_eq!(t.steps, 1, "{per_pixel} B/px, {after:?} after: {t:?}");
        }
    }
}

#[test]
fn the_strip_shows_within_a_frame_while_a_page_goes_in_bands() {
    let per_pixel = 2.5;
    let t = served(&page_shown(), per_pixel);
    // The link still carries the page's first band when the strip changes.
    let within = on_link(per_pixel) + 4 * PICTURE;
    assert!(t.whole.is_some_and(|w| w <= within), "{t:?}");
    assert_eq!(t.steps, 1, "{t:?}");
}
