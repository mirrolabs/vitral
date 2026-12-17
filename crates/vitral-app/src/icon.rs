// SPDX-License-Identifier: AGPL-3.0-only
//! Vitral's icon, drawn: a rounded square with the 7 by 7 block "V" mark.
//!
//! The same pixels are the window's and the tray's icon, the PNG files of
//! the Linux applications menu, and the icon built into the Windows
//! programs (`build/windows_icon.rs`, which includes this file), so this
//! module uses the standard library only.

/// The logo: a "V" of 7 by 7 blocks, its left arm blue, its right arm white.
pub const LOGO_BLUE: [(u8, u8); 13] = [
    (0, 0),
    (1, 0),
    (0, 1),
    (1, 1),
    (1, 2),
    (2, 2),
    (1, 3),
    (2, 3),
    (2, 4),
    (3, 4),
    (2, 5),
    (3, 5),
    (3, 6),
];
/// The logo's right arm, white.
pub const LOGO_WHITE: [(u8, u8); 10] = [
    (5, 0),
    (6, 0),
    (5, 1),
    (6, 1),
    (4, 2),
    (5, 2),
    (4, 3),
    (5, 3),
    (4, 4),
    (4, 5),
];

/// The icon, `side` pixels square, as RGBA rows from the top: a rounded
/// square with generous breathing room around the centered 7x7 block "V"
/// mark.
pub fn rgba(side: usize) -> Vec<u8> {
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
    let mut paint_block = |bx: u8, by: u8, color: [u8; 3]| {
        let x0 = pad + f32::from(bx) * pitch;
        let y0 = pad + f32::from(by) * pitch;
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
    for &(x, y) in &LOGO_BLUE {
        paint_block(x, y, [94, 162, 255]);
    }
    for &(x, y) in &LOGO_WHITE {
        paint_block(x, y, [245, 247, 250]);
    }
    rgba
}
