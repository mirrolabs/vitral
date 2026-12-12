// SPDX-License-Identifier: AGPL-3.0-only
//! Takes the pictures of a monitor through the system's own screen capture
//! (xcap), in a thread of its own, into the picture the sender reads
//! ([`Latest`]), in one of two ways ([`Method`]). The cursor is not in the
//! pictures: [`crate::cursor`] sends it apart.

// Used by the system's capture, on Windows only.
#[cfg_attr(not(windows), allow(dead_code))]
mod audit;
// Used by the system's capture, on Windows only.
#[cfg_attr(not(windows), allow(dead_code))]
mod flash;
// Used by the system's capture, on Windows only.
#[cfg_attr(not(windows), allow(dead_code))]
mod flush;
#[cfg(windows)]
mod graphics;
// Used by the system's capture, on Windows only.
#[cfg_attr(not(windows), allow(dead_code))]
mod pace;
mod read;
#[cfg_attr(not(windows), allow(dead_code))]
mod settle;
// Used by the system's capture, on Windows only.
#[cfg_attr(not(windows), allow(dead_code))]
mod watch;
// Used by the system's capture, on Windows only.
#[cfg(windows)]
mod log;
#[cfg_attr(not(windows), allow(dead_code))]
mod regions;
mod window_list;

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use vitral_sender::screen::pixels::{self, update};
use vitral_sender::screen::Latest;
use vitral_sender::Result;

use crate::place::Place;
use xcap::image::RgbaImage;
use xcap::Monitor;

/// A monitor of this computer: where it is on the desktop and its size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub name: String,
    /// The monitor's model, as it names itself (its EDID), if it does.
    pub model: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

/// The monitors of this computer, the primary first.
pub fn monitors() -> Result<Vec<(Monitor, Shown)>> {
    let mut found: Vec<(Monitor, Shown)> = Monitor::all()
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter_map(|m| describe(&m).map(|s| (m, s)))
        .collect();
    found.sort_by_key(|(_, s)| !s.primary);
    Ok(found)
}

/// How the pictures are taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Method {
    /// Windows Graphics Capture: the system hands over a picture from the
    /// graphics card when the screen changes. Windows 10 (1903) and later.
    Graphics,
    /// Read the whole screen at a steady pace (`--fps`): works everywhere,
    /// for processor time even while the screen stays still.
    Read,
}

impl Default for Method {
    fn default() -> Self {
        if cfg!(windows) {
            Method::Graphics
        } else {
            Method::Read
        }
    }
}

/// How long to wait before reading again a screen that the system does not
/// let read, such as its sign-in prompt.
const RETRY: Duration = Duration::from_secs(1);

fn same(a: &Shown, b: &Shown) -> bool {
    (a.x, a.y, a.width, a.height) == (b.x, b.y, b.width, b.height)
}

/// Where `monitor` is and its size, if the system says.
fn describe(monitor: &Monitor) -> Option<Shown> {
    Some(Shown {
        name: monitor.name().unwrap_or_default(),
        model: monitor.friendly_name().unwrap_or_default(),
        x: monitor.x().ok()?,
        y: monitor.y().ok()?,
        width: monitor.width().ok()?,
        height: monitor.height().ok()?,
        primary: monitor.is_primary().unwrap_or(false),
    })
}

/// Starts taking the pictures of the monitor `shown`, wherever `place`
/// says it is now, into `latest`: by
/// `method`, or by reading at most `fps` times a second where the system's
/// capture cannot start.
pub fn start(
    shown: Shown,
    place: &Arc<Place>,
    latest: Arc<Latest>,
    method: Method,
    fps: u32,
) -> Result<()> {
    // The first picture here, to fail before serving anyone, and to show
    // the screen at once: the system's capture may wait for a change.
    let monitor = find(&shown).ok_or("the monitor is gone")?;
    let first = monitor.capture_image().map_err(|e| e.to_string())?;
    let blank = is_blank_rgba(&first);
    if blank {
        first_picture(&latest, first.dimensions());
    } else {
        record(&latest, &first);
    }
    if method == Method::Graphics {
        match graphics(&shown, place, &latest) {
            Ok(()) => {
                if blank {
                    latest.settle();
                }
                return Ok(());
            }
            Err(e) => {
                say!(
                    "the system's screen capture cannot start ({e}); \
                     reading the screen {fps} times a second instead"
                );
            }
        }
    }
    thread::Builder::new()
        .name("capture".into())
        .spawn(move || read::follow(&shown, &latest, fps))?;
    Ok(())
}

#[cfg(windows)]
fn graphics(shown: &Shown, place: &Arc<Place>, latest: &Arc<Latest>) -> Result<()> {
    graphics::start(shown, place, latest)
}

#[cfg(not(windows))]
fn graphics(_: &Shown, _: &Arc<Place>, _: &Arc<Latest>) -> Result<()> {
    Err("it exists only on Windows".into())
}

/// The monitor at the place and of the size of `shown`.
fn find(shown: &Shown) -> Option<Monitor> {
    Monitor::all()
        .ok()?
        .into_iter()
        .find(|m| describe(m).is_some_and(|s| same(&s, shown)))
}

/// Records a black picture of `size` for a monitor whose first picture is
/// blank, if nothing was recorded for it yet. A monitor just made is blank,
/// white on a tablet, until the system draws its desktop, which took 6 s
/// once: with no picture, a device that connected waited for its first one
/// until it gave up and connected again; with the blank one, it showed a
/// white screen. Black, sent at once, shows as the page's own background
/// until the desktop comes; the blank pictures are never recorded before it
/// ([`flash`], [`flush`]).
fn first_picture(latest: &Latest, (width, height): (u32, u32)) {
    if latest.pictures() > 0 {
        return;
    }
    let black = RgbaImage::from_pixel(width, height, xcap::image::Rgba([0, 0, 0, 255]));
    record(latest, &black);
}

/// True if `picture` is a single solid colour (e.g. an unpainted virtual monitor).
fn is_blank_rgba(picture: &RgbaImage) -> bool {
    let (w, h) = picture.dimensions();
    pixels::blank(picture.as_raw(), w as usize, h as usize, 0) != pixels::Blank::No
}

/// Takes in a picture, RGBA.
fn record(latest: &Latest, picture: &RgbaImage) {
    let (width, height) = picture.dimensions();
    latest.record_with((width, height), Instant::now(), |screen, rows| {
        update(
            picture.as_raw(),
            (width as usize, 0, 0),
            screen,
            rows,
            pixels::rgba,
        )
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use xcap::image::Rgba;

    #[test]
    fn solid_white_and_black_initial_captures_are_detected_as_blank() {
        let white = RgbaImage::from_pixel(64, 64, Rgba([255, 255, 255, 255]));
        let black = RgbaImage::from_pixel(64, 64, Rgba([0, 0, 0, 255]));
        assert!(is_blank_rgba(&white));
        assert!(is_blank_rgba(&black));

        let mut painted = white;
        for y in 48..64 {
            for x in 0..64 {
                painted.put_pixel(x, y, Rgba([16, 120, 240, 255]));
            }
        }
        assert!(!is_blank_rgba(&painted));
    }
}
