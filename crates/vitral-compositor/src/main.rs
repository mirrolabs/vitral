// SPDX-License-Identifier: AGPL-3.0-only
//! `vitral-compositor`: a Wayland compositor whose screen is a Vitral receiver.
//!
//! Applications started inside it (with its `WAYLAND_DISPLAY`) do not appear
//! on the local screen: each of their windows becomes a layer that is sent to
//! a receiver over the network.
//!
//! ```sh
//! vitral-compositor --connect 192.168.1.11:7420 -- foot
//! ```
//!
//! Only applications that draw into shared memory are supported for now; GTK
//! and Qt applications fall back to it automatically when no GPU buffer
//! sharing is offered.

#[cfg(target_os = "linux")]
mod compositor;
#[cfg(target_os = "linux")]
mod shm;

#[cfg(target_os = "linux")]
use clap::Parser;

/// Command-line options.
#[cfg(target_os = "linux")]
#[derive(Parser, Debug)]
#[command(version, about = "Show Wayland applications on a Vitral receiver")]
pub struct Args {
    /// Links to receivers, as every sender opens them.
    #[command(flatten)]
    pub link: vitral_sender::LinkArgs,
    /// Width of the remote screen, in pixels.
    #[arg(long, default_value_t = 1280)]
    pub width: u32,
    /// Height of the remote screen, in pixels.
    #[arg(long, default_value_t = 720)]
    pub height: u32,
    /// Frames per second at most.
    #[arg(long, default_value_t = 60)]
    pub fps: u32,
    /// Keyboard layout of the receiver's keyboard, as an XKB layout name
    /// such as `us`, `latam` or `es`. Defaults to the XKB default.
    #[arg(long, default_value = "")]
    pub keyboard_layout: String,
    /// Program to start inside the compositor, with its arguments.
    #[arg(last = true)]
    pub command: Vec<String>,
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    match compositor::run(Args::parse()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("vitral-compositor: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("vitral-compositor runs on Linux only");
    std::process::exit(1);
}
