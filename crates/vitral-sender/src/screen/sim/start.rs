// SPDX-License-Identifier: AGPL-3.0-only
//! The Start menu opened from a device with the Windows key, and closed,
//! and an app's context menu opened with a right click, on a steady screen
//! whose windows decide where the video shows: whether their animations go
//! as video, inside their windows only, the taskbar and the desktop's icons
//! beside them staying exact.
//!
//! On Windows the Start menu is a window of class
//! `Windows.UI.Core.CoreWindow`, kept listed and cloaked while closed, and
//! shown by uncloaking it. Its opening slides it up and fades it in over
//! some 300 ms; its closing, the reverse, over some 200 ms. A context menu
//! is a window of class `#32768`, made as it opens.

use vitral_proto::Message;

use super::listed::{shown, Window};
use super::{serve_listed, Listed, Report, Run};
use crate::screen::WindowRect;

/// The screen: 32 by 20 tiles.
const SIZE: (u32, u32) = (1024, 640);
/// The taskbar, the Start menu above it, an app window beside and its
/// context menu, as left, top, right and bottom.
const TASKBAR: (u32, u32, u32, u32) = (0, 600, 1024, 640);
const START: (u32, u32, u32, u32) = (256, 64, 768, 584);
const APP: (u32, u32, u32, u32) = (0, 0, 512, 384);
const POPUP: (u32, u32, u32, u32) = (320, 112, 576, 464);
/// When the menu opens and how long it animates, when it closes and how
/// long that animates, in frames; the key or the click that opens it comes
/// two frames before.
const OPENS: u32 = 90;
const OPENING: u32 = 18;
const CLOSES: u32 = OPENS + OPENING + 60;
const CLOSING: u32 = 12;
const FRAMES: u32 = CLOSES + CLOSING + 45;
/// How far the menu slides as it opens, in pixels.
const SLIDE: u32 = 64;

/// The window that opens: where, its class, whether it is listed as the
/// shell's, from which frame it is listed while it shows, what the device
/// sends to open it, and whether it fades in as it slides or slides
/// opaque.
#[derive(Clone, Copy)]
struct Menu {
    rect: (u32, u32, u32, u32),
    class: &'static str,
    shell: bool,
    listed_from: u32,
    opened_by: fn() -> Message,
    fades: bool,
}

fn windows_key() -> Message {
    // The left Windows key, as a Linux input event code.
    Message::Key {
        key: 125,
        pressed: true,
    }
}

fn right_click() -> Message {
    Message::PointerButton {
        button: vitral_proto::buttons::RIGHT,
        pressed: true,
    }
}

/// The Start menu, listed from frame `listed_from` as a shell window or not,
/// fading in as it slides or not.
fn start(listed_from: u32, shell: bool, fades: bool) -> Menu {
    Menu {
        rect: START,
        class: "Windows.UI.Core.CoreWindow",
        shell,
        listed_from,
        opened_by: windows_key,
        fades,
    }
}

fn inside((x0, y0, x1, y1): (u32, u32, u32, u32), x: u32, y: u32) -> bool {
    x >= x0 && x < x1 && y >= y0 && y < y1
}

/// How far the menu is open at frame `i`, out of [`OPENING`]: 0 closed.
fn open(i: u32) -> u32 {
    match i {
        i if i < OPENS => 0,
        i if i < OPENS + OPENING => i - OPENS,
        i if i < CLOSES => OPENING,
        i if i < CLOSES + CLOSING => (CLOSES + CLOSING - i) * OPENING / CLOSING,
        _ => 0,
    }
}

/// The desktop's saturated icons, the app's page, the taskbar and, as far
/// as it is open, the menu: slid down by what is left of [`SLIDE`], and
/// blended over what is below if it fades.
fn picture(menu: Menu, i: u32, out: &mut [u32]) {
    let rect = menu.rect;
    let step = open(i);
    let offset = SLIDE * (OPENING - step) / OPENING;
    for (p, px) in out.iter_mut().enumerate() {
        let (x, y) = (p as u32 % SIZE.0, p as u32 / SIZE.0);
        let below = if inside(TASKBAR, x, y) {
            0x0020_2020 + (x / 48 % 2) * 0x0010_1010
        } else if inside(APP, x, y) {
            if (x / 12 + y / 20) % 7 == 0 {
                0x0030_3030
            } else {
                0x00f0_f0f0
            }
        } else if (x / 48 + y / 48) % 2 == 0 {
            0x0025_d366
        } else {
            0x00e0_2020
        };
        *px = if step > 0 && inside(rect, x, y) && y >= rect.1 + offset {
            let (mx, my) = (x - rect.0, y - rect.1 - offset);
            // Tiles and lines of text.
            let item = if (mx / 96 + my / 96) % 3 == 0 {
                0x0040_80c0
            } else if (mx / 6 + my / 4) % 5 == 0 && my % 24 < 16 {
                0x00e8_e8e8
            } else {
                0x002b_2b2b
            };
            let alpha = if menu.fades { step } else { OPENING };
            blend(below, item, alpha, OPENING)
        } else {
            below
        };
    }
}

/// `over` blended over `under` at `a` out of `of`.
fn blend(under: u32, over: u32, a: u32, of: u32) -> u32 {
    let channel = |shift: u32| {
        let (u, o) = ((under >> shift) & 0xff, (over >> shift) & 0xff);
        ((u * (of - a) + o * a) / of) << shift
    };
    channel(16) | channel(8) | channel(0)
}

fn rect(id: u64, (x0, y0, x1, y1): (u32, u32, u32, u32)) -> WindowRect {
    WindowRect {
        id,
        x: x0 as i32,
        y: y0 as i32,
        width: x1 - x0,
        height: y1 - y0,
    }
}

/// How the recorder lists the windows at frame `i`, topmost first.
fn windows(i: u32, menu: Menu) -> Vec<Window> {
    let mut list: Vec<Window> = Vec::new();
    if i >= menu.listed_from && open(i) > 0 {
        list.push((rect(0x5a, menu.rect), menu.class, menu.shell));
    }
    list.push((rect(1, TASKBAR), "Shell_TrayWnd", true));
    list.push((rect(2, APP), "Chrome_WidgetWin_1", false));
    list.push((rect(3, (0, 0, SIZE.0, SIZE.1)), "Progman", true));
    list
}

/// Serves `menu` opening and closing.
fn run(menu: Menu) -> Report {
    let picture = move |i: u32, out: &mut [u32]| picture(menu, i, out);
    let run = Run {
        size: SIZE,
        frames: FRAMES,
        picture: &picture,
        finger: &|_| None,
    };
    let listed = Listed {
        windows: &|i| windows(i, menu),
        input: &|i| (i == OPENS - 2).then(menu.opened_by),
    };
    serve_listed(&run, &listed)
}

/// Asserts that `menu`'s opening and closing went as video, but for a
/// frame or two each, that no tile of the taskbar or the desktop showed
/// the video, and that nothing was left behind.
fn animates_as_video(name: &str, menu: Menu) {
    let report = run(menu);
    let spans = [
        ("opening", (OPENS + 1, OPENS + OPENING)),
        ("closing", (CLOSES + 1, CLOSES + CLOSING)),
    ];
    for (part, span) in spans {
        let (frames, video, _) = shown(&report, SIZE.0, menu.rect, span, &[menu.rect, APP]);
        eprintln!("{name} {part}: {frames} frames, {video} as video");
        assert!(
            video + 2 >= frames && frames > 0,
            "{name} {part}: {video} of {frames}"
        );
    }
    let (_, _, beside) = shown(&report, SIZE.0, menu.rect, (1, FRAMES), &[menu.rect, APP]);
    assert_eq!(
        beside, 0,
        "{name}: a tile of the taskbar or the desktop showed the video"
    );
    assert_eq!((report.shown_at_end, report.stale_at_end), (0, 0), "{name}");
}

#[test]
fn the_start_menu_animates_as_video_inside_its_window_only() {
    let opening = (OPENS + 1, OPENS + OPENING);
    // Listed as a shell window, as the taskbar is, the Start menu's
    // animation went exactly, picture by picture.
    let shell = run(start(0, true, true));
    let (frames, video, beside) = shown(&shell, SIZE.0, START, opening, &[START, APP]);
    eprintln!("start as a shell window: {frames} frames, {video} as video, {beside} beside");
    assert!(frames >= OPENING - 2, "{frames}");
    assert_eq!((video, beside), (0, 0));
    // Listed only 500 ms after it opens, the time a cloaked window was
    // remembered for, its tiles were the desktop's and the app's while it
    // animated.
    let late = run(start(OPENS + 30, false, true));
    let (_, video, _) = shown(&late, SIZE.0, START, opening, &[START, APP]);
    eprintln!("start listed late: {video} frames as video");
    assert_eq!(video, 0);
    // Listed as it shows, as a window that animates, whether it fades in
    // or only slides.
    animates_as_video("start", start(0, false, true));
    animates_as_video("start sliding", start(0, false, false));
}

#[test]
fn a_context_menu_animates_as_video_inside_its_window_only() {
    let menu = Menu {
        rect: POPUP,
        class: "#32768",
        shell: false,
        listed_from: 0,
        opened_by: right_click,
        fades: true,
    };
    animates_as_video("context menu", menu);
}
