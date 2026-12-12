// SPDX-License-Identifier: AGPL-3.0-only
//! Sending a recorded screen, whatever records it: the picture as last
//! recorded ([`Latest`]), how a recorded picture is compared with it
//! ([`pixels`]), and the loop that serves it to receivers ([`serve`]), with
//! their input passed to the desktop through an [`Input`]. A recorder that
//! knows where the windows are says so with each picture, and a window that
//! moved is copied by the receiver ([`moves`]). `vitral-display` records
//! GNOME's monitors through PipeWire, with their windows where Vitral's
//! extension lists them; `vitral-windows` records a monitor of Windows,
//! with its windows.

mod cost;
pub(crate) mod cursor_size;
pub use cursor_size::set_cursor_size;
pub mod latest;
mod load;
pub mod moves;
pub mod pixels;
mod serve;
#[cfg(test)]
mod sim;
mod switches;
mod touched;

pub use latest::{Changed, CursorImage, Latest, News, Pointer};
pub use load::{capture_fps, reserve_system_headroom, worker_threads};
pub use moves::{WindowClass, WindowRect};
pub use serve::{mark_seen, serve, Input, Screen, Serving};
pub use switches::Switches;

/// Forgets the paired device `device` ([`crate::Links::forget`]) and lets
/// go of its link on whichever of `screens` shows it: it must pair again,
/// with a new code, to connect. Says so in the log.
pub fn forget<'a>(
    program: &str,
    links: &crate::Links,
    device: &str,
    screens: impl Iterator<Item = &'a std::sync::Arc<Latest>>,
) {
    match links.forget(device) {
        Ok(true) => say!(program, "device {device} is forgotten; it must pair again"),
        Ok(false) => say!(program, "device {device} was not paired"),
        Err(e) => say!(program, "device {device} could not be forgotten: {e}"),
    }
    for latest in screens {
        latest.let_go(device);
    }
}

#[cfg(test)]
mod tests;
