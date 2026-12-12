// SPDX-License-Identifier: AGPL-3.0-only
//! High-rate pointer tracking on GNOME through Vitral's Shell extension.
//!
//! Mutter's PipeWire cursor metadata is quantized to stage vblanks and halved
//! by its `max_framerate` gate (~18–34 Hz on 60 Hz monitors). Vitral's GNOME
//! Shell extension listens directly to `Meta.CursorTracker` and streams 20-byte
//! `(x, y, flags)` datagrams over a local Unix socket at up to 250 Hz, with
//! zero polling when idle. PipeWire metadata continues supplying cursor shape
//! bitmaps whenever the cursor changes.
//!
//! GNOME Shell disables the extension while the screen is locked. The listener
//! calls `WatchCursor` again until the extension answers (module `watch`), and the
//! PipeWire positions are used while the extension's are not current.
//! Only datagrams GNOME Shell's process sends are taken (module `socket`).

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use zbus::blocking::{Connection, Proxy};
use zbus::proxy::CacheProperties;
use zbus::zvariant::OwnedObjectPath;

use super::windows::{placed_monitor, Placed, NAME};
use crate::screen::{CursorImage, Latest, Pointer};
pub use socket::Bound;
use watch::Watch;

mod socket;
mod watch;

const PATH: &str = "/com/mirrolabs/Vitral/Windows";
/// Size of one extension cursor datagram: `f64 x, f64 y, u32 flags`.
const PACKET_LEN: usize = 20;
/// Flag bit indicating the system cursor is currently visible.
const FLAG_VISIBLE: u32 = 1;
/// How often the monitor's logical bounds are re-read once known.
const MONITOR_KEPT: Duration = Duration::from_secs(1);
/// How often a newly added virtual monitor's bounds are checked until found.
const MONITOR_WAIT: Duration = Duration::from_millis(100);
/// Read timeout so the listener thread observes teardown cleanly at 0% idle CPU.
const READ_TIMEOUT: Duration = Duration::from_millis(250);

/// Cursor sprite D-Bus tuple returned by `GetCursorSprite`:
/// `(width, height, hot_x, hot_y, texture_scale, stride, rgba)`.
type RawSprite = (u32, u32, i32, i32, f64, u32, Vec<u8>);

/// Maximum cursor bitmap edge accepted from the Shell extension.
const MAX_CURSOR_EDGE: u32 = 256;

/// Running fast-cursor listener for one recorded GNOME monitor.
pub struct Cursor {
    stop: Arc<AtomicBool>,
    active: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Cursor {
    /// Starts receiving high-rate pointer coordinates (and cursor shapes when
    /// `fetch_shapes` is true) from Vitral's GNOME Shell extension for the
    /// screen recorded on `stream` into `latest`.
    ///
    /// `bound` is the socket [`subscribe`] returned, if any: the extension
    /// already sends to it. Without it, a new socket is bound and subscribed.
    pub fn start(
        connection: &Connection,
        stream: OwnedObjectPath,
        connector: Arc<OnceLock<String>>,
        latest: Arc<Latest>,
        fetch_shapes: bool,
        bound: Option<Bound>,
    ) -> io::Result<Self> {
        let bound = match bound {
            Some(bound) => bound,
            None => Bound::new(READ_TIMEOUT)?,
        };
        let stop = Arc::new(AtomicBool::new(false));
        let active = Arc::new(AtomicBool::new(false));
        let conn = connection.clone();
        let stop_flag = Arc::clone(&stop);
        let active_flag = Arc::clone(&active);

        let thread = thread::Builder::new()
            .name("gnome-cursor".into())
            .spawn(move || {
                run(
                    conn,
                    stream,
                    connector,
                    latest,
                    bound,
                    fetch_shapes,
                    stop_flag,
                    active_flag,
                );
            })?;
        Ok(Self {
            stop,
            active,
            thread: Some(thread),
        })
    }

    /// True while the GNOME Shell extension delivers current coordinates for
    /// this monitor, so PipeWire capture applies only cursor bitmaps.
    pub fn active(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.active)
    }

    /// Stops the listener thread and removes its Unix socket.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.active.store(false, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Cursor {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Binds a socket and asks Vitral's GNOME Shell extension to send the cursor
/// to it with `WatchCursor`.
///
/// Returns the socket only once `WatchCursor` succeeded. It fails where the
/// extension is not running, lacks `WatchCursor`, or refuses a program not
/// among its callers, and where the socket cannot be bound.
pub fn subscribe(connection: &Connection) -> Option<Bound> {
    let mut bound = Bound::new(READ_TIMEOUT).ok()?;
    let ok: bool = extension_proxy(connection)
        .ok()?
        .call("WatchCursor", &(bound.path(),))
        .ok()?;
    bound.subscribed = ok;
    ok.then_some(bound)
}

/// The process that owns the extension's bus name: GNOME Shell.
fn shell_pid(connection: &Connection) -> Option<i32> {
    let name = zbus::names::BusName::try_from(NAME).ok()?;
    let pid = zbus::blocking::fdo::DBusProxy::new(connection)
        .ok()?
        .get_connection_unix_process_id(name)
        .ok()?;
    i32::try_from(pid).ok()
}

/// The proxy of Vitral's GNOME Shell extension.
fn extension_proxy(connection: &Connection) -> zbus::Result<Proxy<'static>> {
    zbus::blocking::proxy::Builder::new(connection)
        .destination(NAME)?
        .path(PATH)?
        .interface(NAME)?
        .cache_properties(CacheProperties::No)
        .build()
}

fn proxies(
    connection: &Connection,
    stream: OwnedObjectPath,
) -> zbus::Result<(Proxy<'static>, Proxy<'static>)> {
    let extension = extension_proxy(connection)?;
    let stream_proxy = zbus::blocking::proxy::Builder::new(connection)
        .destination(super::SCREEN_CAST)?
        .path(stream)?
        .interface("org.gnome.Mutter.ScreenCast.Stream")?
        .cache_properties(CacheProperties::No)
        .build()?;
    Ok((extension, stream_proxy))
}

#[allow(clippy::too_many_arguments)]
fn run(
    connection: Connection,
    stream: OwnedObjectPath,
    connector: Arc<OnceLock<String>>,
    latest: Arc<Latest>,
    bound: Bound,
    fetch_shapes: bool,
    stop: Arc<AtomicBool>,
    active: Arc<AtomicBool>,
) {
    let Ok((extension, stream_proxy)) = proxies(&connection, stream) else {
        return;
    };

    let socket_path = bound.path();
    let uid = socket::own_uid();
    let mut shell = None;
    let mut watch = Watch::default();
    if bound.subscribed {
        watch.called(true, Instant::now());
        shell = shell_pid(&connection);
    }
    let mut lost = false;
    let mut cached_monitor: Option<(Placed, Instant)> = None;
    let mut last_monitor_miss: Option<Instant> = None;
    let mut last_sent: Option<(i32, i32, bool)> = None;
    let mut last_visible = false;
    let mut last_shape_seq: u16 = 0;
    let mut last_monitor_width: i32 = 0;
    let mut buf = [0u8; 64];

    while !stop.load(Ordering::Acquire) && !latest.is_closed() {
        let now = Instant::now();
        if watch.due(now) {
            let was = watch.subscribed();
            let ok: bool = extension
                .call("WatchCursor", &(socket_path.as_str(),))
                .unwrap_or(false);
            if ok {
                shell = shell_pid(&connection);
            }
            if watch.called(ok, now) {
                // The extension may have restarted: its shape sequence too.
                last_shape_seq = 0;
                last_sent = None;
                last_visible = false;
                if lost {
                    lost = false;
                    say!(
                        super::PROGRAM,
                        "GNOME Shell's extension sends the cursor again"
                    );
                }
            } else if was && !ok {
                lost = true;
                say!(
                    super::PROGRAM,
                    "GNOME Shell's extension stopped answering WatchCursor: \
                     the cursor follows PipeWire's positions until it answers again"
                );
            }
        }
        if !watch.live(now) {
            active.store(false, Ordering::Release);
        }
        if !watch.subscribed() {
            thread::sleep(READ_TIMEOUT);
            continue;
        }

        let (n, sender) = match bound.recv(&mut buf) {
            Ok(received) => received,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(_) => break,
        };

        if !socket::trusted(sender, uid, shell) {
            continue;
        }
        let Some((gx, gy, visible_global, shape_seq)) = decode_packet(&buf[..n]) else {
            continue;
        };
        watch.heard(Instant::now());
        let Some(picture) = latest.size() else {
            continue;
        };
        let now = Instant::now();
        let monitor = match cached_monitor {
            Some((placed, at)) if now.saturating_duration_since(at) < MONITOR_KEPT => placed,
            _ => {
                if cached_monitor.is_none()
                    && last_monitor_miss
                        .is_some_and(|t| now.saturating_duration_since(t) < MONITOR_WAIT)
                {
                    continue;
                }
                match placed_monitor(&connection, &stream_proxy, &connector, picture) {
                    Some(placed) => {
                        cached_monitor = Some((placed, now));
                        last_monitor_miss = None;
                        placed
                    }
                    None => {
                        last_monitor_miss = Some(now);
                        continue;
                    }
                }
            }
        };

        active.store(true, Ordering::Release);
        let (x, y, visible) = map_to_monitor(gx, gy, visible_global, monitor, picture);
        let shape_changed =
            shape_seq != 0 && (shape_seq != last_shape_seq || monitor.width != last_monitor_width);
        if fetch_shapes && visible && shape_changed {
            last_shape_seq = shape_seq;
            last_monitor_width = monitor.width;
            let monitor_scale = f64::from(picture.0) / f64::from(monitor.width.max(1));
            if let Some(image) = fetch_cursor_sprite(&extension, monitor_scale) {
                latest.set_cursor_image(image);
            }
        }
        if !visible && !last_visible {
            continue;
        }
        let state = (x, y, visible);
        if last_sent == Some(state) {
            continue;
        }
        last_sent = Some(state);
        last_visible = visible;
        latest.point(Pointer {
            x,
            y,
            visible,
            image: None,
            caret: None,
        });
    }

    active.store(false, Ordering::Release);
    if watch.subscribed() {
        let _: zbus::Result<bool> = extension.call("WatchCursor", &("",));
    }
}

/// Requests the active cursor sprite from Vitral's GNOME Shell extension and
/// converts it to straight-alpha ARGB8888 [`CursorImage`], scaling to match
/// Mutter's physical cursor size on HiDPI / scaled monitors.
fn fetch_cursor_sprite(extension: &Proxy<'_>, monitor_scale: f64) -> Option<CursorImage> {
    let (w, h, hot_x, hot_y, texture_scale, stride, rgba): RawSprite =
        extension.call("GetCursorSprite", &()).ok()?;
    let image = rgba_to_cursor_image(w, h, hot_x, hot_y, 1, stride, &rgba)?;
    Some(scale_cursor_image(image, texture_scale, monitor_scale))
}

/// Scales `image` to match Mutter's physical cursor factor
/// `scale = texture_scale * monitor_scale`:
/// - `scale <= 1.0` (e.g. a 2x HiDPI sprite on a 100% monitor) encodes the
///   extra detail in `density` (`1..=4`) so receivers draw it crisp.
/// - `scale > 1.0` (e.g. a 1x Wayland client cursor like Chrome on a 200%
///   scaled monitor) upscales the sprite cleanly so it matches 2x desktop
///   cursors instead of appearing half-size.
pub(crate) fn scale_cursor_image(
    mut image: CursorImage,
    texture_scale: f64,
    monitor_scale: f64,
) -> CursorImage {
    let scale = texture_scale * monitor_scale;
    if !scale.is_finite() || scale <= 0.0 {
        return image;
    }
    if scale > 1.05 {
        image.density = 1;
        let percent = (scale * 100.0).round().clamp(100.0, 400.0) as u32;
        return crate::screen::cursor_size::resized(&image, percent);
    }
    image.density = (1.0 / scale).round().clamp(1.0, 4.0) as u8;
    image
}

/// Converts straight-alpha RGBA8888 sprite bytes from `GetCursorSprite` into a
/// validated [`CursorImage`].
pub(crate) fn rgba_to_cursor_image(
    width: u32,
    height: u32,
    hot_x: i32,
    hot_y: i32,
    density: u8,
    stride: u32,
    rgba: &[u8],
) -> Option<CursorImage> {
    if width == 0 || height == 0 || width > MAX_CURSOR_EDGE || height > MAX_CURSOR_EDGE {
        return None;
    }
    let row_bytes = (width as usize).checked_mul(4)?;
    let stride = (stride as usize).max(row_bytes);
    let mut pixels = Vec::with_capacity((width * height) as usize);
    for y in 0..height as usize {
        let start = y.checked_mul(stride)?;
        let row = rgba.get(start..start + row_bytes)?;
        pixels.extend(
            row.chunks_exact(4)
                .map(|p| u32::from_be_bytes([p[3], p[0], p[1], p[2]])),
        );
    }
    Some(CursorImage {
        width: width as u16,
        height: height as u16,
        hot_x: hot_x.clamp(0, width as i32 - 1) as u16,
        hot_y: hot_y.clamp(0, height as i32 - 1) as u16,
        pixels,
        density: density.clamp(1, 4),
    })
}

/// Decodes one 20-byte cursor datagram (`f64 x, f64 y, u32 flags`), where bit 0
/// is pointer visibility and bits 16..31 carry the 16-bit cursor shape sequence.
pub(crate) fn decode_packet(bytes: &[u8]) -> Option<(f64, f64, bool, u16)> {
    if bytes.len() < PACKET_LEN {
        return None;
    }
    let x = f64::from_le_bytes(bytes[0..8].try_into().ok()?);
    let y = f64::from_le_bytes(bytes[8..16].try_into().ok()?);
    let flags = u32::from_le_bytes(bytes[16..20].try_into().ok()?);
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    Some((x, y, flags & FLAG_VISIBLE != 0, (flags >> 16) as u16))
}

/// Maps global compositor coordinates `(gx, gy)` to pixel coordinates on
/// `monitor`, returning `(x, y, visible)`.
pub(crate) fn map_to_monitor(
    gx: f64,
    gy: f64,
    visible_global: bool,
    monitor: Placed,
    picture: (u32, u32),
) -> (i32, i32, bool) {
    if monitor.width <= 0 || monitor.height <= 0 || picture.0 == 0 || picture.1 == 0 {
        return (0, 0, false);
    }
    let sx = f64::from(picture.0) / f64::from(monitor.width);
    let sy = f64::from(picture.1) / f64::from(monitor.height);
    let rx = ((gx - f64::from(monitor.x)) * sx).round();
    let ry = ((gy - f64::from(monitor.y)) * sy).round();
    let inside = rx >= 0.0 && ry >= 0.0 && rx < f64::from(picture.0) && ry < f64::from(picture.1);
    (rx as i32, ry as i32, visible_global && inside)
}

#[cfg(test)]
mod tests;
