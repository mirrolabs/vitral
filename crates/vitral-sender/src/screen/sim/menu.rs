// SPDX-License-Identifier: AGPL-3.0-only
//! A menu's small animation beside still, saturated icons, on a steady
//! screen and not: whether the video layer starts and stops with it, and
//! whether the icons ever show the video's picture.
//!
//! A tablet's menu animated some 260 of its 4000 tiles at 10 to 15 pictures
//! a second: the video layer started and stopped every second, and the
//! icons beside the menu pulsed in saturation, from the video's 4:2:0
//! picture to the exact one and back.

use super::{serve_on, Report, Run};
use crate::motion::TILE;

/// The screen: 30 by 19 tiles.
const SIZE: (u32, u32) = (960, 600);
/// The menu's animation, in tiles: 8 by 8, about the share of a tablet's
/// screen the menu took.
const MENU: (u32, u32, u32, u32) = (10, 6, 18, 14);
/// 10 s at 60 frames a second.
const FRAMES: u32 = 600;

fn inside((c0, r0, c1, r1): (u32, u32, u32, u32), column: u32, row: u32) -> bool {
    column >= c0 && column < c1 && row >= r0 && row < r1
}

/// The frame the menu's animation starts at, 1.5 s in: the first picture,
/// all of the screen, shows the video layer, which rests by then.
const ANIMATES: u32 = 90;

/// Frame `i`: from [`ANIMATES`], the menu's animation at 15 pictures a
/// second, for 0.6 s then still for 0.6 s by turns; saturated icons all
/// around, which never change.
fn picture(i: u32, out: &mut [u32]) {
    let i = i.saturating_sub(ANIMATES);
    let step = if (i / 36) % 2 == 0 { i / 4 } else { i / 36 * 9 };
    for (p, px) in out.iter_mut().enumerate() {
        let (x, y) = (p as u32 % SIZE.0, p as u32 / SIZE.0);
        *px = if inside(MENU, x / TILE, y / TILE) {
            // Flat squares that change colour in place, which cost the link
            // little exactly and are no scroll.
            let shade = step % 6 + 1;
            if (x / 16 + y / 16) % 2 == 0 {
                shade * 0x0020_2020
            } else {
                0x00ff_ffff - shade * 0x0010_1010
            }
        } else if (x / 48 + y / 48) % 2 == 0 {
            0x0025_d366
        } else {
            0x00e0_2020
        };
    }
}

fn run(steady: bool) -> Report {
    let run = Run {
        size: SIZE,
        frames: FRAMES,
        picture: &picture,
        finger: &|_| None,
    };
    serve_on(&run, true, steady)
}

/// How many times the layer showed again after it was hidden, and in how
/// many looks a tile outside the menu showed the video.
fn starts_and_beside(report: &Report) -> (u32, u32) {
    let columns = SIZE.0.div_ceil(TILE);
    let (mut starts, mut beside, mut was) = (0, 0, false);
    // Looks start at frame 1.
    for look in &report.looks[ANIMATES as usize - 1..] {
        let shows = !look.hidden;
        starts += u32::from(shows && !was);
        was = shows;
        let out = look.shown.iter().enumerate().any(|(i, &s)| {
            let i = i as u32;
            s && !inside(MENU, i % columns, i / columns)
        });
        beside += u32::from(out);
    }
    (starts, beside)
}

#[test]
fn a_menu_animation_starts_no_video_beside_still_icons_on_a_steady_screen() {
    let (before, after) = (run(false), run(true));
    let (before, after) = (starts_and_beside(&before), starts_and_beside(&after));
    eprintln!("starts, looks with a still icon in the video: {before:?}, steady {after:?}");
    assert!(
        before.1 > 0,
        "the icons beside it showed the video: {before:?}"
    );
    assert!(before.0 > 0, "the animation started the video: {before:?}");
    assert!(after.0 <= 1, "{after:?}");
    assert_eq!(after.1, 0, "a still icon showed the video: {after:?}");
}
