// SPDX-License-Identifier: AGPL-3.0-only
//! Where GNOME's windows are, as Vitral's GNOME Shell extension lists them
//! (`crates/vitral-display/gnome-extension`, `docs/window-moves-gnome.md`):
//! asked with each picture, so that a window moved is copied by the
//! receiver rather than sent again ([`crate::screen::moves`]).
//!
//! GNOME lists windows to no other program with their places: its own
//! `org.gnome.Shell.Introspect` gives sizes without places, in no stacking
//! order, and only to its portals. The extension answers with the frame of
//! each window shown, topmost first, in the compositor's coordinates; the
//! screen cast says where a mirrored monitor is in them (its stream's
//! `position` and `size`), the display configuration where a monitor added
//! for a device is (GNOME 46 gives a virtual monitor's stream neither), and
//! the picture how many of its pixels that is.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use zbus::blocking::{Connection, Proxy};
use zbus::proxy::CacheProperties;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

use crate::screen::WindowRect;

/// The extension, as GNOME Shell knows it.
pub const EXTENSION: &str = "vitral-windows@mirrolabs.com";
/// The bus name the extension takes, and its interface.
pub const NAME: &str = "com.mirrolabs.Vitral.Windows";
const PATH: &str = "/com/mirrolabs/Vitral/Windows";

/// How long after the extension did not answer it is asked again: it may
/// be enabled while the sender runs.
const ASK_AGAIN: Duration = Duration::from_secs(5);
/// How long where the monitor is stays known before it is read again: a
/// monitor rearranged in Settings moves in the compositor's coordinates,
/// while a resolution/scale change invalidates the cache immediately.
const MONITOR_KEPT: Duration = Duration::from_secs(5);

/// A window as the extension lists it: its identifier, then its frame's x,
/// y, width and height in the compositor's coordinates.
pub type Listed = (u64, i32, i32, u32, u32);

/// Where the recorded monitor is in the compositor's coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Asks the extension where the windows of one recorded monitor are.
pub struct Windows {
    connection: Connection,
    extension: Proxy<'static>,
    stream: Proxy<'static>,
    /// The connector of a monitor added for a device, once known
    /// ([`super::Session::connector`]).
    connector: Arc<OnceLock<String>>,
    monitor: Option<(Placed, (u32, u32), Instant)>,
    /// When the extension last did not answer.
    unanswered: Option<Instant>,
}

impl Windows {
    /// Lists the windows of the monitor that the screen-cast stream at
    /// `stream` records, over `connection`, the one that made the stream;
    /// on a monitor added for a device, placed by its `connector`, once
    /// known ([`super::Session::connector`]).
    pub fn new(
        connection: &Connection,
        stream: OwnedObjectPath,
        connector: Arc<OnceLock<String>>,
    ) -> zbus::Result<Self> {
        let extension = zbus::blocking::proxy::Builder::new(connection)
            .destination(NAME)?
            .path(PATH)?
            .interface(NAME)?
            .cache_properties(CacheProperties::No)
            .build()?;
        let stream = zbus::blocking::proxy::Builder::new(connection)
            .destination(super::SCREEN_CAST)?
            .path(stream)?
            .interface("org.gnome.Mutter.ScreenCast.Stream")?
            .cache_properties(CacheProperties::No)
            .build()?;
        Ok(Self {
            connection: connection.clone(),
            extension,
            stream,
            connector,
            monitor: None,
            unanswered: None,
        })
    }

    /// Whether the extension did not answer the last time it was asked.
    pub fn unanswered(&self) -> bool {
        self.unanswered.is_some()
    }

    /// The windows shown on the monitor, in the pixels of its `picture`,
    /// topmost first, as they were when the picture was `taken` (in
    /// nanoseconds of the monotonic clock, as PipeWire's buffer headers
    /// say), or as they are now where that is unknown; `None` where the
    /// extension does not answer or the monitor's place is unknown.
    pub fn list(&mut self, picture: (u32, u32), taken: Option<i64>) -> Option<Vec<WindowRect>> {
        let now = Instant::now();
        if self.unanswered.is_some_and(|at| now < at + ASK_AGAIN) {
            return None;
        }
        // The extension takes microseconds, and 0 for now.
        let at = taken.map_or(0, |ns| (ns / 1000).max(0));
        let listed: Vec<Listed> = match self.extension.call("GetWindows", &(at,)) {
            Ok(listed) => listed,
            Err(_) => {
                self.unanswered = Some(now);
                return None;
            }
        };
        self.unanswered = None;
        let monitor = match self.monitor {
            Some((placed, size, at)) if size == picture && now < at + MONITOR_KEPT => placed,
            _ => {
                let placed = self.placed(picture)?;
                self.monitor = Some((placed, picture, now));
                placed
            }
        };
        Some(on_monitor(&listed, monitor, picture))
    }
}

impl Windows {
    /// Where the recorded monitor is: as its stream says, or as the display
    /// configuration says of its connector.
    fn placed(&self, picture: (u32, u32)) -> Option<Placed> {
        placed_monitor(&self.connection, &self.stream, &self.connector, picture)
    }
}

/// Where a recorded GNOME monitor lies in compositor coordinates: as its
/// screen-cast stream says, or as `DisplayConfig` says of its `connector`.
pub(super) fn placed_monitor(
    connection: &Connection,
    stream: &Proxy<'_>,
    connector: &OnceLock<String>,
    picture: (u32, u32),
) -> Option<Placed> {
    let parameters: HashMap<String, OwnedValue> = stream.get_property("Parameters").ok()?;
    if let Some(placed) = placement(&parameters, picture) {
        return Some(placed);
    }
    let connector = connector.get()?;
    let screen = super::placement::place_of(connection, connector).ok()??;
    (screen.width > 0 && screen.height > 0).then_some(Placed {
        x: screen.x,
        y: screen.y,
        width: screen.width,
        height: screen.height,
    })
}

/// Where a screen-cast stream's `Parameters` say its monitor is. Without a
/// `size`, as before GNOME added it, the monitor is taken to be as large as
/// its `picture`.
pub fn placement(parameters: &HashMap<String, OwnedValue>, picture: (u32, u32)) -> Option<Placed> {
    let pair = |key: &str| -> Option<(i32, i32)> {
        <(i32, i32)>::try_from(parameters.get(key)?.try_clone().ok()?).ok()
    };
    let (x, y) = pair("position")?;
    let (width, height) = match pair("size") {
        Some(size) => size,
        None => (
            i32::try_from(picture.0).ok()?,
            i32::try_from(picture.1).ok()?,
        ),
    };
    (width > 0 && height > 0).then_some(Placed {
        x,
        y,
        width,
        height,
    })
}

/// The windows of `listed` that show on `monitor`, in the pixels of its
/// `picture`, in the same order. A monitor scaled by GNOME has more pixels
/// than it is large in the compositor's coordinates: the frames are scaled
/// by as much, their edges rounded, so that windows side by side stay so.
pub fn on_monitor(listed: &[Listed], monitor: Placed, picture: (u32, u32)) -> Vec<WindowRect> {
    let sx = f64::from(picture.0) / f64::from(monitor.width);
    let sy = f64::from(picture.1) / f64::from(monitor.height);
    // An edge at `v` in the compositor's coordinates, in the picture's
    // pixels from `origin`; `as` saturates, so no edge overflows.
    let edge = |v: i64, origin: i32, scale: f64| ((v - i64::from(origin)) as f64 * scale).round();
    listed
        .iter()
        .filter_map(|&(id, x, y, width, height)| {
            let left = edge(i64::from(x), monitor.x, sx);
            let right = edge(i64::from(x) + i64::from(width), monitor.x, sx);
            let top = edge(i64::from(y), monitor.y, sy);
            let bottom = edge(i64::from(y) + i64::from(height), monitor.y, sy);
            let shown = right > 0.0
                && bottom > 0.0
                && left < f64::from(picture.0)
                && top < f64::from(picture.1);
            (shown && right > left && bottom > top).then_some(WindowRect {
                id,
                x: left as i32,
                y: top as i32,
                width: (right - left) as u32,
                height: (bottom - top) as u32,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
