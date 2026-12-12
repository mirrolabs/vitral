// SPDX-License-Identifier: AGPL-3.0-only
//! A screen-cast and remote-desktop session with GNOME (Mutter), over its
//! D-Bus interfaces `org.gnome.Mutter.ScreenCast` and
//! `org.gnome.Mutter.RemoteDesktop`.
//!
//! The screen cast either records a new virtual monitor, which GNOME then
//! treats like any connected monitor, or mirrors an existing one. The remote
//! desktop session, linked to it, injects the receiver's pointer, keyboard
//! and fingers, on a touch screen of GNOME's. GNOME ends both sessions when
//! this program disconnects from D-Bus.

pub mod fingers;
mod input;
mod placement;
pub mod preserve;
mod scroll;
// Window places and high-rate cursor positions are told to a recorded screen,
// which comes with video, as is the window list.
#[cfg(feature = "video")]
pub mod cursor;
#[cfg(feature = "video")]
pub mod listing;
#[cfg(feature = "video")]
pub mod windows;

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use vitral_proto::Message;

use crate::played::Played;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

#[cfg(feature = "video")]
pub use cursor::Cursor;
pub use placement::{
    added_monitor, desktop, monitors, primary, set_primary, set_scale, AddedMonitor, Desktop,
};
#[cfg(feature = "video")]
pub use windows::Windows;

const PROGRAM: &str = "vitral-display";
const SCREEN_CAST: &str = "org.gnome.Mutter.ScreenCast";
const REMOTE_DESKTOP: &str = "org.gnome.Mutter.RemoteDesktop";

/// What GNOME records.
pub enum Source {
    /// A new monitor, of the size the capture negotiates.
    Virtual,
    /// The monitor on this connector (such as `eDP-1`), or the primary one.
    Mirror(Option<String>),
}

/// How GNOME's screen cast carries the cursor (`org.gnome.Mutter.ScreenCast`
/// `cursor-mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorMode {
    /// Hidden from recorded pictures (`0`); the cursor is streamed separately
    /// via Vitral's GNOME Shell extension (`WatchCursor`).
    Hidden = 0,
    /// Embedded in recorded pictures (`1`); the receiver hides its own cursor.
    Embedded = 1,
    /// Delivered apart from pictures in PipeWire cursor metadata (`2`).
    Metadata = 2,
}

impl CursorMode {
    /// Human-readable mode name for diagnostic logs.
    pub fn name(self) -> &'static str {
        match self {
            Self::Hidden => "hidden",
            Self::Embedded => "embedded",
            Self::Metadata => "metadata",
        }
    }
}

/// Chooses the Mutter screen-cast `cursor-mode` for this GNOME session.
///
/// Mutter < 48 (including GNOME 46 on Ubuntu 24.04) connects a global stage
/// `prepare-frame` listener in `METADATA` mode (`2`) that fires for every
/// monitor (including the laptop panel), emitting empty `CURSOR_ONLY` buffers
/// at ~60 Hz and overwriting `last_frame_timestamp_us`. Because Mutter's
/// `max_framerate` gate drops real video frames arriving within
/// `1 / max_framerate`, virtual monitors drop to ~1–6 fps at 60 Hz (~15 fps
/// at 120 Hz). Mutter 48 and later watch each view for `SKIPPED_PAINT`
/// instead, and `METADATA` mode keeps the full frame rate there.
///
/// On GNOME < 48 the mode is `Hidden` once Vitral's extension answered
/// `WatchCursor` for this program (250 Hz datagrams, zero video-pixel cursor
/// cost), or `Embedded` otherwise so native cursor shapes work immediately
/// without frame-rate collapse. An extension that exports `WatchCursor` but
/// refuses this program sends no cursor: `Hidden` would show none.
pub fn choose_cursor_mode(shell_major: Option<u32>, watching_cursor: bool) -> CursorMode {
    match shell_major {
        Some(major) if major < 48 => {
            if watching_cursor {
                CursorMode::Hidden
            } else {
                CursorMode::Embedded
            }
        }
        _ => CursorMode::Metadata,
    }
}

/// Parses the major version from a GNOME Shell version string (`"46.0"`, `"48.2"`,
/// `"49.alpha"`).
fn parse_shell_major(version: &str) -> Option<u32> {
    version.trim().split('.').next()?.parse().ok()
}

/// Reads the running GNOME Shell major version from `org.gnome.Shell.ShellVersion`.
fn shell_major_version(connection: &Connection) -> Option<u32> {
    let read = || -> zbus::Result<String> {
        let proxy: Proxy<'_> = zbus::blocking::proxy::Builder::new(connection)
            .destination("org.gnome.Shell")?
            .path("/org/gnome/Shell")?
            .interface("org.gnome.Shell")?
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()?;
        proxy.get_property("ShellVersion")
    };
    let version = read().ok()?;
    parse_shell_major(&version)
}

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// A running session. Dropping it ends the session.
pub struct Session {
    remote: Proxy<'static>,
    stream: OwnedObjectPath,
    /// PipeWire node that carries the recorded pictures.
    pub node: u32,
    /// Cursor recording mode negotiated with Mutter for this session.
    cursor_mode: CursorMode,
    /// The thread that plays the receivers' input ([`input`]).
    input: Played,
    /// The connector of a monitor added for a device, once known.
    connector: Arc<OnceLock<String>>,
    connection: Connection,
    /// The socket Vitral's extension already sends the cursor to, until
    /// [`Session::cursor`] takes it.
    #[cfg(feature = "video")]
    watching: std::sync::Mutex<Option<cursor::Bound>>,
}

fn explain(e: zbus::Error) -> Box<dyn std::error::Error + Send + Sync> {
    format!(
        "GNOME refused the screen cast ({e}). vitral-display needs a GNOME session on \
         Wayland, started from that session's terminal"
    )
    .into()
}

impl Session {
    /// Starts a session recording `source`.
    pub fn start(source: &Source) -> Result<Self> {
        let connection = Connection::session().map_err(|e| {
            format!("no D-Bus session bus ({e}); run this inside a desktop session")
        })?;
        let (remote, session_id) = remote_desktop_session(&connection)?;
        let cast = screen_cast_session(&connection, session_id)?;
        let shell_major = shell_major_version(&connection);
        #[cfg(feature = "video")]
        let watching = cursor::subscribe(&connection);
        #[cfg(feature = "video")]
        let cursor_mode = choose_cursor_mode(shell_major, watching.is_some());
        #[cfg(not(feature = "video"))]
        let cursor_mode = choose_cursor_mode(shell_major, false);
        if cursor_mode != CursorMode::Metadata {
            if let Some(major) = shell_major {
                say!(
                    PROGRAM,
                    "GNOME {major}: recording cursor as {} to avoid Mutter < 48 frame-rate throttling",
                    cursor_mode.name()
                );
            }
        }
        let stream = record(&cast, source, cursor_mode)?;
        let stream_proxy = Proxy::new(
            &connection,
            SCREEN_CAST,
            stream.clone(),
            "org.gnome.Mutter.ScreenCast.Stream",
        )?;
        let mut added = stream_proxy.receive_signal("PipeWireStreamAdded")?;
        remote.call_method("Start", &()).map_err(explain)?;
        let node: u32 = added
            .next()
            .ok_or("GNOME did not start the screen cast")?
            .body()
            .deserialize()?;
        // GNOME creates its virtual keyboard on the first key event and drops
        // that event: a Shift press and release gets the keyboard ready.
        const SHIFT: u32 = 42;
        for pressed in [true, false] {
            remote.call_method("NotifyKeyboardKeycode", &(SHIFT, pressed))?;
        }
        let connector: Arc<OnceLock<String>> = Arc::default();
        let added =
            matches!(source, Source::Virtual).then(|| (connection.clone(), Arc::clone(&connector)));
        let input = Played::start(
            PROGRAM,
            input::Remote {
                remote: remote.clone(),
                stream: stream.clone(),
                fingers: fingers::Fingers::default(),
                touch_shown: false,
                scale: input::Scale {
                    added,
                    factor: 1.0,
                    read: None,
                },
                scroll: scroll::Scroll::default(),
            },
        )?;
        Ok(Self {
            remote,
            stream,
            node,
            cursor_mode,
            input,
            connector,
            connection,
            #[cfg(feature = "video")]
            watching: std::sync::Mutex::new(watching),
        })
    }

    /// How Mutter carries the cursor for this session's PipeWire stream.
    pub fn cursor_mode(&self) -> CursorMode {
        self.cursor_mode
    }

    /// Where to say the connector of the monitor recorded, where it is a
    /// monitor added for a device: its stream does not say where it is,
    /// and the display configuration does, by connector. The windows on it
    /// and the input's positions are placed by it.
    pub fn connector(&self) -> Arc<OnceLock<String>> {
        Arc::clone(&self.connector)
    }

    /// Where the windows of the recorded monitor are, as Vitral's GNOME
    /// Shell extension lists them ([`windows`]).
    #[cfg(feature = "video")]
    pub fn windows(&self) -> Result<Windows> {
        Ok(Windows::new(
            &self.connection,
            self.stream.clone(),
            self.connector(),
        )?)
    }

    /// Streams high-rate pointer positions (and cursor shapes when Mutter runs
    /// in `Hidden` mode) for the recorded monitor from Vitral's GNOME Shell
    /// extension into `latest` ([`cursor`]).
    #[cfg(feature = "video")]
    pub fn cursor(&self, latest: Arc<crate::screen::Latest>) -> std::io::Result<Cursor> {
        let watching = self.watching.lock().ok().and_then(|mut w| w.take());
        Cursor::start(
            &self.connection,
            self.stream.clone(),
            self.connector(),
            latest,
            self.cursor_mode == CursorMode::Hidden,
            watching,
        )
    }

    /// Delivers one input message from a receiver, to be played on GNOME
    /// in the input thread; other messages are ignored there.
    pub fn deliver(&self, msg: Message) -> Result<()> {
        self.input.deliver(msg, Instant::now())
    }

    /// The same, for a message that came off the link at `heard`, which
    /// the log of fingers times from.
    pub fn deliver_heard(&self, msg: Message, heard: Instant) -> Result<()> {
        self.input.deliver(msg, heard)
    }

    /// Where input may be queued from another thread
    /// ([`crate::played::Played::feed`]).
    pub fn feed(&self) -> crate::played::Feed {
        self.input.feed()
    }
}

/// GNOME takes the receivers' input of a screen it records.
#[cfg(feature = "video")]
impl crate::screen::Input for Session {
    fn deliver(&self, msg: Message) -> Result<()> {
        Session::deliver(self, msg)
    }

    fn deliver_heard(&self, msg: Message, heard: Instant) -> Result<()> {
        Session::deliver_heard(self, msg, heard)
    }

    fn feed(&self) -> Option<crate::played::Feed> {
        Some(Session::feed(self))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // The input queued is played, and no finger stays down on GNOME's
        // touch screen, before the session ends.
        self.input.stop();
        let _ = self.remote.call_method("Stop", &());
    }
}

/// A monitor as GNOME's display configuration lists it: connector, and the
/// manufacturer, product and serial its EDID gives.
type MonitorSpec = (String, String, String, String);
type Mode = (
    String,
    i32,
    i32,
    f64,
    f64,
    Vec<f64>,
    HashMap<String, OwnedValue>,
);
type Monitor = (MonitorSpec, Vec<Mode>, HashMap<String, OwnedValue>);
type LogicalMonitor = (
    i32,
    i32,
    f64,
    u32,
    bool,
    Vec<MonitorSpec>,
    HashMap<String, OwnedValue>,
);
type State = (
    u32,
    Vec<Monitor>,
    Vec<LogicalMonitor>,
    HashMap<String, OwnedValue>,
);

/// A remote desktop session, which takes the receiver's input, and its
/// identifier, which ties the screen cast to it.
fn remote_desktop_session(connection: &Connection) -> Result<(Proxy<'static>, String)> {
    let remote_desktop = Proxy::new(
        connection,
        REMOTE_DESKTOP,
        "/org/gnome/Mutter/RemoteDesktop",
        REMOTE_DESKTOP,
    )?;
    let path: OwnedObjectPath = remote_desktop.call("CreateSession", &()).map_err(explain)?;
    let remote = Proxy::new(
        connection,
        REMOTE_DESKTOP,
        path,
        "org.gnome.Mutter.RemoteDesktop.Session",
    )?;
    let session_id: String = remote.get_property("SessionId")?;
    Ok((remote, session_id))
}

/// A screen cast session tied to the remote desktop session `session_id`.
fn screen_cast_session(connection: &Connection, session_id: String) -> Result<Proxy<'static>> {
    let screen_cast = Proxy::new(
        connection,
        SCREEN_CAST,
        "/org/gnome/Mutter/ScreenCast",
        SCREEN_CAST,
    )?;
    let options = HashMap::from([("remote-desktop-session-id", Value::from(session_id))]);
    let path: OwnedObjectPath = screen_cast
        .call("CreateSession", &(options,))
        .map_err(explain)?;
    Ok(Proxy::new(
        connection,
        SCREEN_CAST,
        path,
        "org.gnome.Mutter.ScreenCast.Session",
    )?)
}

/// Asks the screen cast to record `source` with `cursor_mode`; returns the
/// stream's path.
fn record(cast: &Proxy<'_>, source: &Source, cursor_mode: CursorMode) -> Result<OwnedObjectPath> {
    let options = HashMap::from([
        ("cursor-mode", Value::U32(cursor_mode as u32)),
        ("is-platform", Value::Bool(true)),
    ]);
    let stream = match source {
        Source::Virtual => cast.call("RecordVirtual", &(options,)),
        Source::Mirror(connector) => cast.call(
            "RecordMonitor",
            &(connector.clone().unwrap_or_default(), options),
        ),
    };
    stream.map_err(explain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gnome_shell_major_versions() {
        assert_eq!(parse_shell_major("46.0"), Some(46));
        assert_eq!(parse_shell_major("48.2"), Some(48));
        assert_eq!(parse_shell_major("49.alpha"), Some(49));
        assert_eq!(parse_shell_major(" 50.1 "), Some(50));
        assert_eq!(parse_shell_major(""), None);
        assert_eq!(parse_shell_major("unknown"), None);
    }

    #[test]
    fn avoids_metadata_cursor_mode_on_mutter_below_48() {
        assert_eq!(choose_cursor_mode(Some(46), true), CursorMode::Hidden);
        assert_eq!(choose_cursor_mode(Some(46), false), CursorMode::Embedded);
        assert_eq!(choose_cursor_mode(Some(47), true), CursorMode::Hidden);
        assert_eq!(choose_cursor_mode(Some(47), false), CursorMode::Embedded);
        assert_eq!(choose_cursor_mode(Some(48), true), CursorMode::Metadata);
        assert_eq!(choose_cursor_mode(Some(48), false), CursorMode::Metadata);
        assert_eq!(choose_cursor_mode(Some(50), false), CursorMode::Metadata);
        assert_eq!(choose_cursor_mode(None, false), CursorMode::Metadata);
    }
}
