// SPDX-License-Identifier: AGPL-3.0-only
//! Monitors of a KDE Plasma 6 desktop.
//!
//! For each device KWin adds a virtual monitor, sized to the device's
//! screen, which the desktop treats like any connected one; KWin records it
//! into PipeWire ([`screencast`]), whose pictures are taken in as GNOME's
//! are ([`crate::capture`]), the cursor beside them. The receivers' pointer,
//! fingers and keys go to it through KWin's fake input ([`input`]): fingers
//! on a touch screen, as on Windows and GNOME. The monitor lasts as long as
//! this program's stream: KWin removes it when the stream closes, also when
//! the program is killed. Its scale is set through `kscreen-doctor`
//! ([`kscreen`]), and the user's own monitors are kept as they were
//! ([`preserve`]). The desktop's
//! windows are listed and moved through a KWin script ([`windows`]).
//!
//! KWin 6.0 to 6.7 let only programs they trust record the screen and give
//! input: those whose `.desktop` file lists the interfaces in
//! `X-KDE-Wayland-Interfaces`. This program writes its own at the start
//! ([`permission`]); KWin 6.8 asks it only of sandboxed programs.

mod input;
mod kscreen;
mod monitors;
mod permission;
mod preserve;
mod screencast;
pub mod windows;

use std::env;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use vitral_proto::Message;
use vitral_sender::gnome::Source;
use vitral_sender::played::Played;
use vitral_sender::screen::Latest;

use crate::capture::{self, Capture};
use screencast::{Stream, What};

pub use kscreen::{primary, scale, set_primary};
pub use monitors::listed as monitors;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// How long KWin takes to show a monitor it added to the other programs.
const SHOWN_WITHIN: Duration = Duration::from_secs(5);

/// True in a KDE Plasma session on Wayland.
pub fn detect() -> bool {
    let desktop = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    env::var_os("WAYLAND_DISPLAY").is_some() && is_kde(&desktop)
}

/// True if `XDG_CURRENT_DESKTOP` names KDE among its desktops.
fn is_kde(desktop: &str) -> bool {
    desktop.split(':').any(|d| d.eq_ignore_ascii_case("KDE"))
}

/// A monitor recorded and driven for the receivers. Dropping it ends the
/// recording first, then the stream, and KWin removes a monitor this
/// program added.
pub struct Session {
    capture: Option<Capture>,
    /// The thread that plays the receivers' input ([`input`]).
    input: Played,
    output: String,
    _stream: Stream,
}

impl Session {
    /// The monitor's name, as KWin calls it (its connector).
    pub fn output(&self) -> &str {
        &self.output
    }

    /// Records `source` into `latest`: a new monitor of `size` pixels at
    /// `refresh` pictures a second, or an existing one.
    pub fn start(
        source: &Source,
        size: Option<(u32, u32)>,
        refresh: u32,
        latest: Arc<Latest>,
    ) -> Result<Self> {
        let (stream, output, size) = match source {
            Source::Virtual => {
                let size = size.ok_or("no size for the new monitor")?;
                let before = preserve::snapshot();
                let name = next_name();
                let stream = Stream::start(What::Virtual {
                    name: &name,
                    description: &name.replace('-', " "),
                    size,
                    scale: 1.0,
                })?;
                let output = monitors::named(&format!("Virtual-{name}"), SHOWN_WITHIN)?;
                if let Some(before) = before {
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(800));
                        preserve::preserve_if_clobbered(&before);
                    });
                }
                (stream, output, size)
            }
            Source::Mirror(connector) => {
                let (global, output, size) = monitors::chosen(connector.as_deref())?;
                (Stream::start(What::Output(global))?, output, size)
            }
        };
        let input = Played::start(crate::PROGRAM, input::Input::new(&output, size)?)?;
        let capture = capture::start(stream.node, Some(size), refresh, latest, None, None);
        Ok(Self {
            capture: Some(capture),
            input,
            output,
            _stream: stream,
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(mut capture) = self.capture.take() {
            capture.stop();
        }
    }
}

impl vitral_sender::screen::Input for Session {
    fn deliver(&self, msg: Message) -> vitral_sender::Result<()> {
        self.input.deliver(msg, Instant::now())
    }

    fn deliver_heard(&self, msg: Message, heard: Instant) -> vitral_sender::Result<()> {
        self.input.deliver(msg, heard)
    }

    fn feed(&self) -> Option<vitral_sender::played::Feed> {
        Some(self.input.feed())
    }
}

/// A name for each monitor added, `Vitral-1` first; KWin calls it
/// `Virtual-Vitral-1`, and its display settings remember it by that name.
fn next_name() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    format!("Vitral-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Readies KWin's permission for this program, before it connects to KWin.
pub fn prepare() {
    match permission::ensure() {
        Ok(true) => say!(
            "KDE Plasma now lets this program record the screen and drive it \
             (~/.local/share/applications/{})",
            permission::FILE
        ),
        Ok(false) => {}
        Err(e) => say!("KDE Plasma's permission file was not written: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kde_is_found_among_the_desktops_named() {
        assert!(is_kde("KDE"));
        assert!(is_kde("ubuntu:KDE"));
        assert!(!is_kde("GNOME"));
        assert!(!is_kde("ubuntu:GNOME"));
        assert!(!is_kde(""));
    }
}
