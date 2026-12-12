// SPDX-License-Identifier: AGPL-3.0-only
//! Sends a monitor of a Windows computer to Vitral receivers.
//!
//! The screen is read through the system's screen capture 30 times a
//! second; the engine sends only what changed of it. The cursor goes apart,
//! drawn by the receiver, and the receivers' pointer and keyboard drive this
//! computer through the system's input injection. One command serves every device; all show the same
//! monitor. The same program runs on X11, where it is tested.
//!
//! ```text
//! vitral-windows --web 0.0.0.0:7421               # browsers show the primary monitor
//! vitral-windows --list-monitors                  # the monitors, by number
//! vitral-windows --monitor 1 --web 0.0.0.0:7421   # the second one
//! ```

/// The name this program gives itself in the log.
#[cfg(any(windows, target_os = "linux"))]
const PROGRAM: &str = "vitral-windows";

/// Writes one line to the log after [`PROGRAM`] ([`vitral_sender::say`]).
#[cfg(any(windows, target_os = "linux"))]
macro_rules! say {
    ($($arg:tt)+) => {
        vitral_sender::say!($crate::PROGRAM, $($arg)+)
    };
}

#[cfg(any(windows, target_os = "linux"))]
mod admin_log;
#[cfg(any(windows, target_os = "linux"))]
mod bring;
#[cfg(any(windows, target_os = "linux"))]
mod capture;
#[cfg(any(windows, target_os = "linux"))]
mod check;
#[cfg(any(windows, target_os = "linux"))]
mod cross_screen;
#[cfg(any(windows, target_os = "linux"))]
mod cursor;
#[cfg(any(windows, target_os = "linux"))]
mod driver;
#[cfg(any(windows, target_os = "linux"))]
mod extend;
#[cfg(any(windows, target_os = "linux"))]
mod fingers;
#[cfg(any(windows, target_os = "linux"))]
mod firewall;
#[cfg(any(windows, target_os = "linux"))]
mod input;
#[cfg(any(windows, target_os = "linux"))]
mod keys;
#[cfg(any(windows, target_os = "linux"))]
mod pen;
#[cfg(any(windows, target_os = "linux"))]
mod place;
#[cfg(any(windows, target_os = "linux"))]
mod primary;
#[cfg(any(windows, target_os = "linux"))]
mod qos;
#[cfg(any(windows, target_os = "linux"))]
mod refresh;
#[cfg(any(windows, target_os = "linux"))]
mod remembered;
#[cfg(any(windows, target_os = "linux"))]
mod sender;
#[cfg(any(windows, target_os = "linux"))]
mod uninstall;

use std::process::ExitCode;

#[cfg(any(windows, target_os = "linux"))]
fn main() -> ExitCode {
    use clap::Parser;

    // Physical pixels everywhere: the captured pictures have them, and the
    // pointer must land where the receiver points on a scaled screen. It has
    // to come before anything that reads a size.
    #[cfg(windows)]
    let _ = enigo::set_dpi_awareness();
    let job = admin_log::start();
    match sender::run(sender::Args::parse()) {
        Ok(()) => {
            if let Some(job) = job {
                admin_log::append(&format!("{job} done"));
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            admin_log::say(&e.to_string());
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn main() -> ExitCode {
    eprintln!("vitral-windows runs on Windows, and on X11 for tests");
    ExitCode::FAILURE
}
