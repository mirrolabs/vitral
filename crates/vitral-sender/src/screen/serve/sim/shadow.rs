// SPDX-License-Identifier: AGPL-3.0-only
//! A restored window minimized on a tablet, its shadow just above the
//! taskbar. The window's place goes as video while it shrinks, and the
//! exact pixels of the desktop it uncovers, a photograph, refill below the
//! video within the bytes the link has room for. Meanwhile the shadow
//! leaves and the taskbar changes, in one picture: together they are more
//! than a small change that goes ahead of the bands (`super::super::pace`).
//! Their rows, where no video shows, show the screen as soon as the link
//! carries them, not once the refill came down to them.

#![cfg(test)]

use std::time::Duration;

use vitral_proto::{touch, Message, Rect};

use super::link::Wire;
use super::{run, Picture, Script, Setup, Times};

/// A tablet's virtual monitor, the restored window, the tail of its shadow
/// below the tiles around it, and the rows the windows keep out of the
/// video: that tail and the taskbar.
const SIZE: (u32, u32) = (2560, 1600);
const WINDOW: Rect = Rect::new(167, 341, 2226, 824);
const SHADOW: Rect = Rect::new(320, 1216, 1664, 64);
const TASKBAR: Rect = Rect::new(0, 1504, 2560, 96);
const BELOW: Rect = Rect::new(0, 1216, 2560, 384);
/// A picture a sixtieth of a second.
const PICTURE: Duration = Duration::from_micros(16_667);
const TAP: Duration = Duration::from_millis(100);
const SHRINKS: Duration = Duration::from_millis(250);

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// The window minimized by a tap on its button: it shrinks towards the
/// taskbar for [`SHRINKS`], a picture each sixtieth of a second. The
/// picture `after` its first takes the shadow away and changes the taskbar.
fn minimized(after: Duration) -> Script {
    let began = TAP + ms(30);
    let mut pictures = Vec::new();
    let mut at = began;
    let mut left = false;
    while at < began + SHRINKS {
        // The window's top comes down as it shrinks.
        let gone = (at - began).as_millis() as u32 * WINDOW.h / SHRINKS.as_millis() as u32;
        let rest = Rect::new(WINDOW.x, WINDOW.y + gone, WINDOW.w, WINDOW.h - gone);
        pictures.push(Picture {
            at,
            changed: vec![rest],
            scene: pictures.is_empty(),
            ..Default::default()
        });
        if !left && at >= began + after {
            left = true;
            pictures.push(Picture {
                at,
                changed: vec![SHADOW, TASKBAR],
                watched: true,
                ..Default::default()
            });
        }
        at += PICTURE;
    }
    let touch = |phase| Message::Touch {
        output: 0,
        id: 1,
        phase,
        x: 2300,
        y: 355,
        size: 0,
    };
    Script {
        size: SIZE,
        pictures,
        inputs: vec![(TAP, touch(touch::DOWN)), (TAP + ms(20), touch(touch::UP))],
        end: at + ms(3000),
        exact: Some(BELOW),
    }
}

/// How long the shadow's rows took to show the desktop, on a screen that
/// is `steady` or not, at 2.5 bytes an exact pixel: a photograph.
fn served(after: Duration, steady: bool) -> Times {
    let setup = Setup {
        fps: 60,
        wire: Wire::calm(),
        per_pixel: 2.5,
        steady,
    };
    let report = run(&minimized(after), setup);
    report.watched.first().copied().unwrap_or_default()
}

#[test]
fn the_shadow_below_a_minimized_window_leaves_within_a_few_frames() {
    // The shadow and the taskbar are 880 KB at this cost, which the link
    // carries in 90 ms beside the video. Behind the refill, they took 580
    // to 760 ms.
    for after in [0, 50, 100, 150, 200] {
        let t = served(ms(after), true);
        assert!(t.whole.is_some_and(|w| w <= ms(200)), "{after} ms: {t:?}");
    }
}
