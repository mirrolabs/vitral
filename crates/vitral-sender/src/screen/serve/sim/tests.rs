// SPDX-License-Identifier: AGPL-3.0-only
//! A phone's touch and a mouse's wheel over a page in a browser, served over
//! a calm Wi-Fi link: a page scrolled by a finger, whose rows move by parts
//! of a pixel so that no copy brings them, then, once it lifted, a tap that
//! shows another page or a page that paints by itself; and a page scrolled
//! by the wheel, by whole rows, copied. Run `cargo test -p vitral-sender
//! --features video -- --ignored --nocapture touch_numbers` for the figures.

#![cfg(test)]

use std::time::Duration;

use vitral_proto::{touch, Message, Rect};

use super::link::Wire;
use super::{run, Picture, Report, Script, Setup, Times};

/// A phone's virtual monitor.
const SIZE: (u32, u32) = (2340, 1080);
/// The page, below the browser's tabs and address bar.
const PAGE: Rect = Rect::new(0, 192, 2340, 888);
/// Another page shown: all but the window's title bar.
const SHOWN: Rect = Rect::new(0, 64, 2340, 1016);
/// When the finger touches and when it lifts.
const DOWN: Duration = Duration::from_millis(100);
const UP: Duration = Duration::from_millis(1100);
/// A picture a sixtieth of a second.
const PICTURE: Duration = Duration::from_micros(16_667);

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn touch(at: Duration, phase: u8, y: i32) -> (Duration, Message) {
    let msg = Message::Touch {
        output: 0,
        id: 1,
        phase,
        x: 1170,
        y,
        size: 0,
    };
    (at, msg)
}

/// The pictures every sixtieth of a second from `from` to `to`, each
/// changing `area`.
fn pictures(from: Duration, to: Duration, area: Rect, copied: bool) -> Vec<Picture> {
    let mut out = Vec::new();
    let mut at = from;
    while at < to {
        out.push(Picture {
            at,
            changed: vec![area],
            copied,
            ..Default::default()
        });
        at += PICTURE;
    }
    out
}

fn script(end: Duration) -> Script {
    Script {
        size: SIZE,
        pictures: Vec::new(),
        inputs: Vec::new(),
        end,
        exact: None,
    }
}

/// A finger that drags the page up for a second, moving every 8 ms; the
/// page follows by parts of a pixel, and comes to rest at whole rows once
/// the finger lifted. Its first picture is watched.
fn finger_scroll() -> Script {
    let mut s = script(UP + ms(1500));
    s.inputs.push(touch(DOWN, touch::DOWN, 900));
    let mut at = DOWN + ms(8);
    while at < UP {
        let y = 900 - (at - DOWN).as_millis() as i32;
        s.inputs.push(touch(at, touch::MOVE, y));
        at += ms(8);
    }
    s.inputs.push(touch(UP, touch::UP, 0));
    s.pictures.extend(pictures(DOWN + ms(30), UP, PAGE, false));
    s.pictures[0].watched = true;
    s.pictures.push(Picture {
        at: UP + PICTURE,
        changed: vec![PAGE],
        rests: true,
        ..Default::default()
    });
    s
}

/// A finger's scroll, then a tap `gap` after it lifted, which shows another
/// page two pictures after it ends; that picture is watched.
fn tap_after_scroll(gap: Duration) -> Script {
    let mut s = finger_scroll();
    s.pictures[0].watched = false;
    let down = UP + gap;
    s.inputs.push(touch(down, touch::DOWN, 100));
    s.inputs.push(touch(down + ms(60), touch::UP, 100));
    let shown = down + ms(60) + 2 * PICTURE;
    s.pictures.push(Picture {
        at: shown,
        changed: vec![SHOWN],
        scene: true,
        watched: true,
        ..Default::default()
    });
    s.end = shown + ms(1500);
    s
}

/// A finger's scroll, then, `gap` after it lifted, the page paints anew by
/// itself, as one that loaded; that picture is watched.
fn paint_after_scroll(gap: Duration) -> Script {
    let mut s = finger_scroll();
    s.pictures[0].watched = false;
    s.pictures.push(Picture {
        at: UP + gap,
        changed: vec![PAGE],
        scene: true,
        watched: true,
        ..Default::default()
    });
    s.end = UP + gap + ms(1500);
    s
}

/// The wheel turned ten times, the page scrolled by whole rows each
/// picture between, copied; its first picture is watched.
fn wheel_scroll() -> Script {
    let mut s = script(UP + ms(1500));
    let mut at = DOWN;
    while at < UP {
        let wheel = Message::PointerAxis {
            horizontal: 0,
            vertical: 120,
        };
        s.inputs.push((at, wheel));
        at += ms(100);
    }
    s.pictures.extend(pictures(DOWN + ms(10), UP, PAGE, true));
    s.pictures[0].watched = true;
    s
}

/// A Wi-Fi link that carries half of [`Wire::calm`]'s, with more jitter.
fn busy() -> Wire {
    Wire {
        bytes_per_second: 40e6 / 8.0,
        trip: ms(5),
        jitter: ms(10),
    }
}

fn served(script: &Script, wire: Wire, fps: u32) -> Report {
    let setup = Setup {
        fps,
        wire,
        per_pixel: 0.25,
        steady: false,
    };
    run(script, setup)
}

fn watched(r: &Report) -> Times {
    r.watched.first().copied().unwrap_or_default()
}

/// What the finger moved, from its first picture to the lift.
const SCROLLING: (Duration, Duration) = (Duration::from_millis(230), UP);

#[test]
fn a_finger_scroll_shows_soon_and_at_the_capture_rate() {
    for wire in [Wire::calm(), busy()] {
        let r = served(&finger_scroll(), wire, 60);
        let t = watched(&r);
        assert!(t.first.is_some_and(|f| f <= ms(30)), "{t:?}");
        let rate = r.rate(SCROLLING.0, SCROLLING.1);
        assert!(rate >= 50.0, "{rate} a second");
    }
}

#[test]
fn a_wheel_scroll_is_copied_as_it_goes() {
    let r = served(&wheel_scroll(), Wire::calm(), 60);
    let t = watched(&r);
    assert!(t.exact.is_some_and(|e| e <= ms(30)), "{t:?}");
    assert_eq!(t.steps, 1);
    let rate = r.rate(SCROLLING.0, SCROLLING.1);
    assert!(rate >= 55.0, "{rate} a second");
}

#[test]
fn a_tap_after_a_finger_scroll_shows_the_new_page_whole_and_soon() {
    for wire in [Wire::calm(), busy()] {
        for gap in [100, 300] {
            let t = watched(&served(&tap_after_scroll(ms(gap)), wire, 60));
            assert!(t.first.is_some_and(|f| f <= ms(100)), "{gap} ms: {t:?}");
            assert_eq!(t.first, t.whole, "{gap} ms: {t:?}");
        }
    }
}

#[test]
fn a_page_painted_once_a_finger_scroll_came_to_rest_shows_whole() {
    // The exact pixels that go below the video once the finger lifted find
    // the page the receiver had, at whole rows: no scroll, which held the
    // video back and sent this page in 7 to 15 bands.
    for (wire, fps) in [(Wire::calm(), 60), (busy(), 120)] {
        for gap in [1000, 1800] {
            let t = watched(&served(&paint_after_scroll(ms(gap)), wire, fps));
            assert!(t.first.is_some_and(|f| f <= ms(100)), "{gap} ms: {t:?}");
            assert_eq!((t.first, t.steps), (t.whole, 1), "{gap} ms: {t:?}");
        }
    }
}

/// The figures for the pull request.
#[test]
#[ignore = "run with -- --ignored --nocapture touch_numbers"]
fn touch_numbers() {
    let ms_of = |d: Option<Duration>| d.map_or("never".into(), |d| d.as_millis().to_string());
    for (name, wire) in [("80 Mbit/s", Wire::calm()), ("40 Mbit/s", busy())] {
        for fps in [60, 120] {
            println!("{name}, --fps {fps}");
            let mut runs: Vec<(String, Script)> = Vec::new();
            for gap in [100, 300, 1000] {
                runs.push((format!("tap {gap} ms after"), tap_after_scroll(ms(gap))));
            }
            for gap in [1000, 1800] {
                runs.push((
                    format!("page paints {gap} ms after"),
                    paint_after_scroll(ms(gap)),
                ));
            }
            runs.push(("finger scroll".into(), finger_scroll()));
            runs.push(("wheel scroll".into(), wheel_scroll()));
            for (what, script) in runs {
                let r = served(&script, wire, fps);
                let t = watched(&r);
                println!(
                    "  {what}: first {} ms, whole {} ms in {} steps, exact {} ms; \
                     {:.0} updates a second while scrolled; {} video pictures, {} KB",
                    ms_of(t.first),
                    ms_of(t.whole),
                    t.steps,
                    ms_of(t.exact),
                    r.rate(SCROLLING.0, SCROLLING.1),
                    r.video,
                    r.bytes >> 10
                );
            }
        }
    }
}
