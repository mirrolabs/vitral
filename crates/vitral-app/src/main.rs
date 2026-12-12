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
    }
    ended
}

/// The window and tray icon, 64 pixels square.
pub fn icon() -> egui::IconData {
    icon_of_side(64)
}

/// The icon, `side` pixels square: a rounded square with generous breathing
/// room around the centered 7x7 block "V" mark.
pub fn icon_of_side(side: usize) -> egui::IconData {
    let s = side as f32;
    // The rim is 1.5 pixels wide at 64 pixels, and as wide in proportion at
    // other sizes.
    let rim_width = 1.5 * s / 64.0;
    let half = s * 0.5;
    let radius = s * 0.23;
    let inner = half - radius;
    let mut rgba = vec![0u8; side * side * 4];
    for py in 0..side {
        let t = py as f32 / (s - 1.0);
        // Subtle obsidian top-to-bottom gradient (#171920 -> #050608).
        let bg = [
            (23.0 + (5.0 - 23.0) * t).round() as u8,
            (25.0 + (6.0 - 25.0) * t).round() as u8,
            (32.0 + (8.0 - 32.0) * t).round() as u8,
        ];
        for px in 0..side {
            let qx = (px as f32 + 0.5 - half).abs() - inner;
            let qy = (py as f32 + 0.5 - half).abs() - inner;
            let dist = (qx.max(0.0).hypot(qy.max(0.0))) + qx.max(qy).min(0.0) - radius;
            let alpha = (0.5 - dist).clamp(0.0, 1.0);
            if alpha <= 0.0 {
                continue;
            }
            let rim = if dist > -rim_width && dist <= 0.0 {
                16u8
            } else {
                0
            };
            let i = (py * side + px) * 4;
            rgba[i] = bg[0].saturating_add(rim);
            rgba[i + 1] = bg[1].saturating_add(rim);
            rgba[i + 2] = bg[2].saturating_add(rim);
            rgba[i + 3] = (alpha * 255.0).round() as u8;
        }
    }
    // 23% breathing margin on all sides: 7x7 mark spans 54% centered cleanly.
    let pad = s * 0.23;
    let pitch = (s - 2.0 * pad) / 7.0;
    let block_size = pitch * 0.82;
    let block_r = block_size * 0.22;
    let mut paint_block = |bx: usize, by: usize, color: [u8; 3]| {
        let x0 = pad + bx as f32 * pitch;
        let y0 = pad + by as f32 * pitch;
        let cx = x0 + block_size * 0.5;
        let cy = y0 + block_size * 0.5;
        let bh = block_size * 0.5 - block_r;
        let min_x = (x0.floor() as usize).min(side);
        let max_x = ((x0 + block_size).ceil() as usize + 1).min(side);
        let min_y = (y0.floor() as usize).min(side);
        let max_y = ((y0 + block_size).ceil() as usize + 1).min(side);
        for py in min_y..max_y {
            for px in min_x..max_x {
                let qx = (px as f32 + 0.5 - cx).abs() - bh;
                let qy = (py as f32 + 0.5 - cy).abs() - bh;
                let dist = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - block_r;
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                let i = (py * side + px) * 4;
                for c in 0..3 {
                    let dst = f32::from(rgba[i + c]);
                    rgba[i + c] = (dst + (f32::from(color[c]) - dst) * cov).round() as u8;
                }
            }
        }
    };
    for (x, y) in ui::blocks::logo_blocks(true) {
        paint_block(x, y, [94, 162, 255]);
    }
    for (x, y) in ui::blocks::logo_blocks(false) {
        paint_block(x, y, [245, 247, 250]);
    }
    egui::IconData {
        rgba,
        width: side as u32,
        height: side as u32,
    }
}
