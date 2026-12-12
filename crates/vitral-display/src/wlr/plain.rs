// SPDX-License-Identifier: AGPL-3.0-only
//! wlroots compositors with no socket of their own to add monitors: labwc,
//! the desktop of Raspberry Pi OS, and others that let programs record
//! their monitors (screencopy). Their monitors are found through Wayland
//! ([`super::outputs`]) and mirrored: every device shows one of them.

use std::ffi::OsStr;

use wayland_client::Connection;

use super::outputs::{list_outputs, Outputs};
use super::Result;

/// The global a compositor offers that lets programs record its monitors.
const SCREENCOPY: &str = "zwlr_screencopy_manager_v1";

/// True if the session is labwc's: labwc names itself in
/// `XDG_CURRENT_DESKTOP` (`labwc:wlroots`, or Raspberry Pi OS's own name
/// that contains it) and gives the programs it starts its `LABWC_PID`.
pub(super) fn is_labwc(desktop: Option<&OsStr>, pid: Option<&OsStr>) -> bool {
    let named = desktop.is_some_and(|d| {
        d.to_string_lossy()
            .split(':')
            .any(|part| part.to_ascii_lowercase().contains("labwc"))
    });
    named || pid.is_some_and(|p| !p.is_empty())
}

/// True if the Wayland compositor of this session lets programs record its
/// monitors: a wlroots one, which this program can mirror. GNOME and KDE
/// record theirs otherwise.
pub(super) fn records_screens() -> bool {
    let Ok(connection) = Connection::connect_to_env() else {
        return false;
    };
    Outputs::bind(&connection).is_ok_and(|outputs| outputs.offers(SCREENCOPY))
}

/// The monitors of the compositor of this session.
pub(super) fn outputs() -> Result<Vec<super::ipc::Output>> {
    let connection = Connection::connect_to_env()
        .map_err(|e| format!("cannot reach the Wayland compositor: {e}"))?;
    list_outputs(&connection)
}
