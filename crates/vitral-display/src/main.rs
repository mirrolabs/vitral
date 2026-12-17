// SPDX-License-Identifier: AGPL-3.0-only
//! Turns Vitral receivers into monitors of a Linux desktop: GNOME, KDE
//! Plasma 6, Sway or Hyprland; or into mirrors of one of labwc (the desktop
//! of Raspberry Pi OS) or of another wlroots compositor.
//!
//! GNOME creates a new monitor for each device that connects, sized to its
//! screen, which appears in the display settings like any connected monitor,
//! so the desktop can be extended onto every device; or, with `--mirror`,
//! every device shows an existing monitor. One command serves them all. The
//! pictures come from GNOME's screen cast through PipeWire as whole frames;
//! the engine sends only what changed, and an area where a video plays goes
//! as a video layer, encoded by the system, to receivers that decode it.
//! Pointer, keyboard and fingers from the receiver go back to GNOME through
//! its remote desktop interface, the fingers on a touch screen of GNOME's,
//! as on a tablet; on Sway and Hyprland the receivers turn fingers into the
//! pointer's clicks and wheel. On Sway and Hyprland the monitors
//! are headless outputs, recorded through screencopy and driven through a
//! virtual pointer and keyboard ([`wlr`]). On KDE Plasma 6, KWin adds the
//! monitors and records them into PipeWire, taken in as GNOME's are, and
//! takes the input through its fake input, fingers on a touch screen
//! ([`kde`]). labwc adds no monitor for
//! other programs: there every device mirrors one of its monitors, recorded
//! and driven the same way.
//!
//! ```text
//! vitral-display --web 0.0.0.0:7421                 # each browser becomes a monitor
//! vitral-display --connect <receiver-ip>:7420        # a native receiver does
//! vitral-display --mirror --web 0.0.0.0:7421         # show the main monitor
//! ```

/// The name this program gives itself in the log.
#[cfg(target_os = "linux")]
const PROGRAM: &str = "vitral-display";

/// Writes one line to the log after [`PROGRAM`] ([`vitral_sender::say`]).
#[cfg(target_os = "linux")]
macro_rules! say {
    ($($arg:tt)+) => {
        vitral_sender::say!($crate::PROGRAM, $($arg)+)
    };
}

#[cfg(target_os = "linux")]
mod capture;
#[cfg(target_os = "linux")]
mod extension;
#[cfg(target_os = "linux")]
mod kde;
#[cfg(target_os = "linux")]
mod sender;
#[cfg(target_os = "linux")]
mod wlr;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    use clap::Parser;
    let args = sender::Args::parse();
    if x11_session() {
        say!(
            "this session runs on X11: vitral-display needs a Wayland session \
             (GNOME, KDE Plasma 6, Sway, Hyprland or labwc)"
        );
        return std::process::ExitCode::FAILURE;
    }
    match sender::run(args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            say!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// True in an X11 session, where no desktop lets this program add or
/// record monitors: the desktops it serves are Wayland compositors.
#[cfg(target_os = "linux")]
fn x11_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_none_or(|v| v.is_empty())
        && std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t.eq_ignore_ascii_case("x11"))
}

#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!(
        "vitral-display runs on Linux, in a GNOME, KDE Plasma, Sway, Hyprland or labwc session"
    );
    std::process::ExitCode::FAILURE
}
