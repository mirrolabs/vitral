// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`]: an animation under a menu, with and without the
//! windows' fence.

use std::time::{Duration, Instant};

use vitral_proto::Rect;

use super::super::Tiles;
use crate::screen::WindowRect;
use crate::windows_map::{Aware, Map, MIXED};

const SCREEN: (u32, u32) = (1024, 768);

fn window(id: u64, x: i32, y: i32, width: u32, height: u32) -> WindowRect {
    WindowRect {
        id,
        x,
        y,
        width,
        height,
    }
}

/// The desktop, topmost first: a taskbar, a menu, the window whose
/// content animates, and another window beside it.
fn desk() -> Vec<WindowRect> {
    vec![
        window(9, 0, 736, 1024, 32),
        window(5, 300, 200, 200, 260),
        window(1, 32, 32, 640, 640),
        window(2, 672, 32, 320, 640),
    ]
}

/// The tiles whose pixels change in each picture: an animation of 16 by
/// 16 tiles in window 1, but where the menu covers a tile whole.
fn animation() -> Vec<(u32, u32)> {
    let under_menu = |c: u32, r: u32| (10..15).contains(&c) && (7..14).contains(&r);
    (3..19)
        .flat_map(|r| (3..19).map(move |c| (c, r)))
        .filter(|&(c, r)| !under_menu(c, r))
        .collect()
}

/// What 3 s of the animation at 30 pictures a second shows, for a layer
/// `steady` or not, with the windows' fence if `fenced`: the owners of the
/// tiles that ever showed the video, how many times a tile flipped in or
/// out once it started, and whether the layer could rest meanwhile.
fn run(steady: bool, fenced: bool) -> (Vec<u32>, u32, bool) {
    let list = desk();
    let grid = Rect::new(0, 0, SCREEN.0, SCREEN.1);
    let map = Map::new(&list, SCREEN, grid);
    let mut t = Tiles::new(SCREEN.0, SCREEN.1);
    t.steady = steady;
    let mut aware = Aware::new("test");
    let start = Instant::now();
    let (mut owners, mut flips, mut rested) = (Vec::new(), 0, false);
    let mut before: Option<Vec<bool>> = None;
    for n in 0..90u32 {
        let now = start + Duration::from_millis(33) * n;
        let touched = if fenced {
            t.fence = aware.fence(&map, &list, now);
            aware
                .filter((&map, &list), animation(), (&t.shown, false), now)
                .0
        } else {
            animation()
        };
        let (_, exact) = t.follow(touched, now, true);
        for r in exact {
            t.outside(r);
        }
        for (i, _) in t.shown.iter().enumerate().filter(|(_, &s)| s) {
            let o = map.owner[i];
            if !owners.contains(&o) {
                owners.push(o);
            }
        }
        rested |= n > 0 && t.rests(now);
        if n >= 10 {
            if let Some(was) = &before {
                flips += was.iter().zip(&t.shown).filter(|(a, b)| a != b).count() as u32;
            }
            before = Some(t.shown.clone());
        }
    }
    owners.sort_unstable();
    (owners, flips, rested)
}

#[test]
fn an_animation_under_a_menu_shows_only_in_its_own_window() {
    for steady in [false, true] {
        let (owners, flips, rested) = run(steady, true);
        eprintln!("steady {steady}, fenced: owners {owners:?}, flips {flips}");
        // Index 2 is the animated window: never the menu (1), the taskbar
        // (0), the window beside (3) or a tile the menu covers in part.
        assert_eq!(owners, [2], "steady {steady}");
        assert_eq!(flips, 0, "steady {steady}: the mask stays put");
        assert!(!rested, "steady {steady}: the layer does not rest");
    }
    // Without the fence, the menu's tiles showed the video beside it.
    let (owners, _, _) = run(false, false);
    eprintln!("not fenced: owners {owners:?}");
    assert!(owners.iter().any(|&o| o == 1 || o == MIXED), "{owners:?}");
}
