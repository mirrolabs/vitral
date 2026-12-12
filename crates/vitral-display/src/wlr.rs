// SPDX-License-Identifier: AGPL-3.0-only
//! Monitors of a wlroots desktop: Sway, Hyprland, labwc and others.
//!
//! On Sway and Hyprland, for each device the compositor adds a headless
//! output, sized to the device's screen and placed right of the other
//! monitors ([`ipc`]); the desktop treats it like any connected monitor.
//! labwc offers no way to add one, unless its user bound the actions that
//! do to keys, which this program then presses ([`labwc`]); without them,
//! and on other wlroots compositors, every device mirrors one of the
//! monitors ([`plain`]). Pictures are recorded through the screencopy
//! protocol ([`capture`]), the pointer drawn in them,
//! with where its windows are where the compositor says it ([`windows`]), so
//! that a window moved is copied by the receiver rather than sent again; the
//! receivers' pointer and keyboard go to it through a virtual pointer and
//! keyboard ([`input`]), and a finger's slide scrolls as a touchpad's
//! fingers do ([`scroll`]). An added output is removed when the screen ends,
//! and when the program is told to stop; one left by a run that was killed
//! is removed at the next start.

mod capture;
mod input;
mod ipc;
mod labwc;
pub mod listing;
mod manage;
mod outputs;
mod plain;
mod programs;
mod scroll;
mod windows;

use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use vitral_proto::Message;
use vitral_sender::gnome::Source;
use vitral_sender::played::Played;
use vitral_sender::screen::Latest;

pub use ipc::Compositor;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// A monitor recorded and driven for the receivers. Dropping it stops capture
/// cleanly BEFORE removing the monitor this program added so Wayland/wlroots
/// compositors (e.g. Hyprland) never hang on output destruction.
pub struct Session {
    compositor: Compositor,
    /// The monitor, and whether this program added it.
    output: String,
    added: bool,
    /// Active screencopy capture handle, shared with the exit hook so capture
    /// is always stopped and joined before `compositor.remove()`.
    capture: Arc<Mutex<Option<capture::Capture>>>,
    /// Set once the added monitor was removed, here or at exit; held while
    /// it is removed, so that the program does not end meanwhile.
    removed: Arc<Mutex<bool>>,
    /// The thread that plays the receivers' input ([`input`]).
    input: Played,
}

impl Session {
    /// The monitor's name, as the compositor calls it.
    pub fn output(&self) -> &str {
        &self.output
    }

    /// Records `source` on `compositor` into `latest`: a new monitor of
    /// `size` at `refresh` pictures a second, or an existing one.
    pub fn start(
        compositor: &Compositor,
        source: &Source,
        size: Option<(u32, u32)>,
        refresh: u32,
        latest: Arc<Latest>,
    ) -> Result<Self> {
        let removed = Arc::new(Mutex::new(false));
        let capture: Arc<Mutex<Option<capture::Capture>>> = Arc::new(Mutex::new(None));
        let (output, added) = match source {
            Source::Virtual => {
                let size = size.ok_or("no size for the new monitor")?;
                let name = compositor.add(size, refresh)?;
                remember(&name);
                let (owner, added, cap, done) = (
                    compositor.clone(),
                    name.clone(),
                    Arc::clone(&capture),
                    Arc::clone(&removed),
                );
                vitral_sender::stdin::undo_at_exit(move || {
                    remove_once(&owner, &added, &cap, &done);
                });
                (name, true)
            }
            Source::Mirror(connector) => (compositor.mirrored(connector.as_deref())?, false),
        };
        let started = Self::drive(
            compositor,
            &output,
            added,
            size,
            Arc::clone(&capture),
            removed,
        );
        if started.is_err() && added {
            let _ = compositor.remove(&output);
            forget(&output);
        }
        let session = started?;
        let started_capture = capture::start(compositor.clone(), output, latest);
        if let Ok(mut guard) = capture.lock() {
            *guard = Some(started_capture);
        }
        Ok(session)
    }

    fn drive(
        compositor: &Compositor,
        output: &str,
        added: bool,
        size: Option<(u32, u32)>,
        capture: Arc<Mutex<Option<capture::Capture>>>,
        removed: Arc<Mutex<bool>>,
    ) -> Result<Self> {
        let size = match size {
            Some(size) => size,
            None => {
                let found = compositor.outputs()?.into_iter().find(|o| o.name == output);
                let o = found.ok_or_else(|| format!("no monitor {output}"))?;
                (u32::try_from(o.width)?, u32::try_from(o.height)?)
            }
        };
        let devices = input::Input::new(output, size, compositor.clone())?;
        let input = Played::start(crate::PROGRAM, devices)?;
        Ok(Self {
            compositor: compositor.clone(),
            output: output.to_owned(),
            added,
            capture,
            removed,
            input,
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.added {
            remove_once(&self.compositor, &self.output, &self.capture, &self.removed);
        } else {
            stop_capture(&self.capture);
        }
    }
}

/// Stops and joins screencopy capture cleanly before tearing down any output.
fn stop_capture(capture: &Mutex<Option<capture::Capture>>) {
    if let Ok(mut guard) = capture.lock() {
        if let Some(mut cap) = guard.take() {
            cap.stop();
        }
    }
}

/// Stops capture first, then removes the monitor `name` this program added,
/// unless `removed` says it was already removed.
fn remove_once(
    compositor: &Compositor,
    name: &str,
    capture: &Mutex<Option<capture::Capture>>,
    removed: &Mutex<bool>,
) {
    let Ok(mut removed) = removed.lock() else {
        return;
    };
    if !*removed {
        *removed = true;
        stop_capture(capture);
        if let Err(e) = compositor.remove(name) {
            say!("could not remove {name}: {e}");
        }
        forget(name);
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

/// Removes the monitors a run that was killed left behind.
pub fn clean_up(compositor: &Compositor) {
    let Some(path) = record() else {
        return;
    };
    let left = fs::read_to_string(&path).unwrap_or_default();
    let names: Vec<&str> = left.lines().filter(|l| !l.is_empty()).collect();
    if names.is_empty() {
        return;
    }
    let present = compositor.outputs().unwrap_or_default();
    for name in names {
        if present.iter().any(|o| o.name == name) && compositor.remove(name).is_ok() {
            say!("removed {name}, left by an earlier run");
        }
    }
    let _ = fs::remove_file(path);
}

/// Where the monitors this program added are noted while they exist, for
/// this compositor's session.
fn record() -> Option<PathBuf> {
    let dir = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?);
    let session = env::var_os("SWAYSOCK")
        .or_else(|| env::var_os("HYPRLAND_INSTANCE_SIGNATURE"))
        .or_else(|| env::var_os("LABWC_PID"))
        .map(|s| s.to_string_lossy().replace(['/', '.'], "-"))
        .unwrap_or_default();
    Some(dir.join(format!("vitral-display{session}.outputs")))
}

fn remember(name: &str) {
    if let Some(path) = record() {
        let mut names = fs::read_to_string(&path).unwrap_or_default();
        names.push_str(name);
        names.push('\n');
        let _ = fs::write(path, names);
    }
}

fn forget(name: &str) {
    if let Some(path) = record() {
        let names = fs::read_to_string(&path).unwrap_or_default();
        let kept: String = names
            .lines()
            .filter(|l| *l != name && !l.is_empty())
            .map(|l| format!("{l}\n"))
            .collect();
        let _ = fs::write(path, kept);
    }
}

#[cfg(test)]
mod tests;
