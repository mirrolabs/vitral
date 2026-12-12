// SPDX-License-Identifier: AGPL-3.0-only
//! The cursor, which the screen capture leaves out: its position, read from
//! the system a few hundred times a second, and its picture, read again when
//! it becomes another cursor (an arrow where the system's cannot be read).

use std::collections::HashMap;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

#[cfg(not(windows))]
use enigo::{Enigo, Mouse, Settings};
use vitral_sender::screen::{CursorImage, Latest, Pointer};

use crate::place::Place;

/// How often the cursor's position is read while over this monitor (250 Hz).
const EVERY: Duration = Duration::from_millis(4);
/// Poll interval while the cursor is on another monitor (~60 Hz).
const AWAY_EVERY: Duration = Duration::from_millis(16);
/// Poll interval while no receiver is connected to this screen (20 Hz).
const IDLE_EVERY: Duration = Duration::from_millis(50);
/// How many cursor ticks pass between text-caret (`GetGUIThreadInfo`) polls (~40 ms / 25 Hz).
#[cfg(windows)]
const CARET_DIVISOR: u8 = 10;

/// An arrow, 12 by 19: '#' black outline, '.' white, ' ' clear.
const ARROW: [&str; 19] = [
    "#           ",
    "##          ",
    "#.#         ",
    "#..#        ",
    "#...#       ",
    "#....#      ",
    "#.....#     ",
    "#......#    ",
    "#.......#   ",
    "#........#  ",
    "#.........# ",
    "#......#####",
    "#...#..#    ",
    "#..# #..#   ",
    "#.#  #..#   ",
    "##    #..#  ",
    "#     #..#  ",
    "       ##   ",
    "            ",
];

/// The arrow as a cursor picture, ARGB with straight alpha, its hot spot at
/// the tip.
pub fn arrow() -> CursorImage {
    let pixels = ARROW
        .iter()
        .flat_map(|row| row.chars())
        .map(|c| match c {
            '#' => 0xff00_0000,
            '.' => 0xffff_ffff,
            _ => 0,
        })
        .collect();
    CursorImage {
        width: 12,
        height: 19,
        hot_x: 0,
        hot_y: 0,
        pixels,
        density: 1,
    }
}

/// The cursor as read from the system: where it points, on the desktop,
/// whether it shows, and which cursor it is; and where the text cursor is
/// (x, y, width, height), where the system says.
type Seen = (i32, i32, bool, usize, Option<(i32, i32, i32, i32)>);

/// Starts following the cursor over `monitor` into `latest`: its position
/// when it moves, shown while it is over the monitor, and its picture when
/// it becomes another cursor.
pub fn start(place: Arc<Place>, latest: Arc<Latest>) -> vitral_sender::Result<()> {
    let mut read = reader()?;
    thread::Builder::new()
        .name("cursor".into())
        .spawn(move || {
            #[cfg(windows)]
            let timer = vitral_win32::timer::HighResTimer::new();
            let mut last: Option<Seen> = None;
            let mut last_visible = false;
            let mut last_caret: Option<(i32, i32, u16, u16)> = None;
            let mut pictures: HashMap<usize, CursorImage> = HashMap::new();
            let mut was_pressed = false;
            loop {
                let showing = latest.showing() > 0;
                let step = if !showing {
                    IDLE_EVERY
                } else if last_visible {
                    EVERY
                } else {
                    AWAY_EVERY
                };
                #[cfg(windows)]
                timer.sleep(step);
                #[cfg(not(windows))]
                thread::sleep(step);
                if latest.is_closed() {
                    break;
                }
                if !showing {
                    was_pressed = false;
                    continue;
                }
                // A click on this monitor: what it opens goes as video from
                // its first, faint picture, as a tap's on a receiver does.
                let pressed = buttons_pressed();
                if pressed && !was_pressed && last_visible {
                    latest.clicked();
                }
                was_pressed = pressed;
                let Some(seen) = read() else {
                    continue;
                };
                if last == Some(seen) {
                    continue;
                }
                let (x, y, shows, shape, caret) = seen;
                let shape_changed = last.map(|l| l.3) != Some(shape);
                last = Some(seen);
                // Where the monitor is now: Windows may have moved it.
                let monitor = place.area();
                let (x, y) = (x - monitor.x, y - monitor.y);
                let inside =
                    x >= 0 && y >= 0 && x < monitor.width as i32 && y < monitor.height as i32;
                let visible = shows && inside;
                let caret = caret.and_then(|c| on_monitor(c, monitor));
                // Do not wake the sender at 250 Hz while the cursor moves on
                // another monitor and neither visibility nor caret changed.
                if !visible && !last_visible && caret == last_caret {
                    continue;
                }
                let image = (shape_changed || (visible && !last_visible)).then(|| {
                    if pictures.len() >= 16 && !pictures.contains_key(&shape) {
                        pictures.clear();
                    }
                    pictures
                        .entry(shape)
                        .or_insert_with(|| picture(shape))
                        .clone()
                });
                last_visible = visible;
                last_caret = caret;
                latest.point(Pointer {
                    x,
                    y,
                    visible,
                    image,
                    caret,
                });
            }
        })?;
    Ok(())
}

#[cfg(windows)]
fn buttons_pressed() -> bool {
    vitral_win32::buttons::pressed()
}

/// Elsewhere, for tests on X11: no clicks of the computer are seen.
#[cfg(not(windows))]
fn buttons_pressed() -> bool {
    false
}

/// The text cursor `caret`, on the desktop, as a place on `monitor`, if it
/// is there.
fn on_monitor(
    (x, y, w, h): (i32, i32, i32, i32),
    monitor: crate::input::Area,
) -> Option<(i32, i32, u16, u16)> {
    let (x, y) = (x - monitor.x, y - monitor.y);
    let inside = x >= 0 && y >= 0 && x < monitor.width as i32 && y < monitor.height as i32;
    let size = |v: i32| u16::try_from(v.clamp(1, 512)).ok();
    inside.then(|| Some((x, y, size(w)?, size(h)?))).flatten()
}

/// Reads the cursor from Windows at full rate (250 Hz) and refreshes the text
/// caret every [`CARET_DIVISOR`] ticks (~25 Hz) to avoid unnecessary window
/// manager queries during rapid mouse motion.
#[cfg(windows)]
fn reader() -> vitral_sender::Result<impl FnMut() -> Option<Seen> + Send> {
    let mut tick: u8 = 0;
    let mut cached_caret: Option<(i32, i32, i32, i32)> = None;
    Ok(move || {
        if tick == 0 {
            cached_caret = vitral_win32::caret::position().map(|c| (c.x, c.y, c.width, c.height));
        }
        tick = (tick + 1) % CARET_DIVISOR;
        vitral_win32::cursor::state().map(|s| (s.x, s.y, s.visible, s.shape, cached_caret))
    })
}

/// Elsewhere, for tests on X11, only its position: the picture is an arrow.
#[cfg(not(windows))]
fn reader() -> vitral_sender::Result<impl FnMut() -> Option<Seen> + Send> {
    let enigo = Enigo::new(&Settings::default()).map_err(|e| e.to_string())?;
    Ok(move || enigo.location().ok().map(|(x, y)| (x, y, true, 0, None)))
}

/// The picture of the cursor `shape`, finer than the monitor where Windows
/// has one ([`FINE`]), or the arrow if it cannot be read.
#[cfg(windows)]
fn picture(shape: usize) -> CursorImage {
    let density = vitral_win32::cursor::picture(shape)
        .map_or(1, |p| (FINE / p.width.max(p.height).max(1)).clamp(1, 4));
    vitral_win32::cursor::fine_picture(shape, density)
        .and_then(|(p, density)| {
            Some(CursorImage {
                width: u16::try_from(p.width).ok()?,
                height: u16::try_from(p.height).ok()?,
                hot_x: u16::try_from(p.hot_x).ok()?,
                hot_y: u16::try_from(p.hot_y).ok()?,
                pixels: p.pixels,
                density: u8::try_from(density).ok()?,
            })
        })
        .unwrap_or_else(arrow)
}

/// How large, in pixels a side, the picture of a cursor is read: a cursor
/// of 48 pixels (Windows' at 150 %) in 96, of 32 in 128. A tablet or a phone
/// shows the picture smaller and enlarges the cursor (the web receiver's
/// `cursor_zoom`), from these finer pixels, sharp.
#[cfg(windows)]
const FINE: u32 = 128;

#[cfg(not(windows))]
fn picture(_shape: usize) -> CursorImage {
    arrow()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrow_is_whole() {
        let a = arrow();
        assert_eq!(a.pixels.len(), usize::from(a.width) * usize::from(a.height));
        assert_eq!(a.pixels[0], 0xff00_0000);
    }

    #[test]
    fn the_text_cursor_is_placed_on_the_monitor_shown() {
        let monitor = crate::input::Area {
            x: 1920,
            y: 0,
            width: 1920,
            height: 1080,
        };
        assert_eq!(
            on_monitor((2000, 300, 2, 18), monitor),
            Some((80, 300, 2, 18))
        );
        assert_eq!(
            on_monitor((100, 300, 2, 18), monitor),
            None,
            "on another monitor"
        );
    }
}
