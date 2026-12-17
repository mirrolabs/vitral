// SPDX-License-Identifier: AGPL-3.0-only
//! The Vitral application, for Linux and Windows: share this screen with
//! tablets, phones and other computers, or use this computer as a screen,
//! without a terminal.
//!
//! This first version runs Vitral's programs (`vitral-display` on Linux,
//! `vitral-windows` on Windows, `vitral-receiver`) found next to it and shows
//! what they say: the address and QR code to open, the pairing code to type,
//! the devices connected and the figures of each second.

// A window, without a console behind it, on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod activation;
mod app;
mod asking;
mod auto_card;
mod background;
mod config;
mod crash;
#[cfg(target_os = "linux")]
mod desktop_entry;
mod events;
mod fonts;
mod gnome_extension;
mod gpu_preference;
mod gpus;
mod icon;
mod monitors;
mod motion;
mod network_check;
mod receive;
mod remember;
mod report;
mod runner;
mod screenshot;
mod session_log;
mod share;
mod support;
mod texts;
mod theme;
mod tray;
mod troubles;
mod ui;
mod usb_connect;

use eframe::egui;

/// The window's app id: the Wayland `app_id` and the X11 `WM_CLASS`.
///
/// It is the name of Vitral's `.desktop` file, from which GNOME and KDE
/// Plasma take the window's icon: `install.sh` writes that file, and so does
/// [`desktop_entry`] for a copy run from its unpacked folder.
pub const APP_ID: &str = "sh.vitral.Vitral";

fn main() -> eframe::Result {
    crash::record_panics();
    // First, so that the desktop has the entry before the window opens.
    #[cfg(target_os = "linux")]
    desktop_entry::keep();
    let viewport = egui::ViewportBuilder::default()
        .with_title("Vitral")
        .with_app_id(APP_ID)
        .with_inner_size([1040.0, 660.0])
        .with_min_inner_size([980.0, 600.0])
        .with_icon(icon());
    let options = eframe::NativeOptions {
        viewport,
        // The system's fonts come from [`fonts::provider`], for the scripts
        // the window speaks.
        system_font_fallback: false,
        ..Default::default()
    };
    let ended = eframe::run_native(
        "Vitral",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            cc.egui_ctx.add_font_provider(fonts::provider());
            Ok(Box::new(app::App::new(&cc.egui_ctx)))
        }),
    );
    if let Err(e) = &ended {
        crash::record(&format!("the window system ended: {e}"));
        // Without its window, the program says so in a box of Windows' own.
        #[cfg(windows)]
        {
            let (title, body) = texts::chosen().texts().window_failed;
            vitral_win32::message::warn(title, &format!("{body}\n\n{e}"));
        }
    }
    ended
}

/// The window and tray icon, 64 pixels square.
pub fn icon() -> egui::IconData {
    icon_of_side(64)
}

/// The icon, `side` pixels square ([`mod@icon`]).
pub fn icon_of_side(side: usize) -> egui::IconData {
    egui::IconData {
        rgba: icon::rgba(side),
        width: side as u32,
        height: side as u32,
    }
}
