// SPDX-License-Identifier: AGPL-3.0-only
//! A QR code drawn in blocks, white on black like everything else, with a
//! scan line sweeping over it while it waits for a device.

use eframe::egui::{Color32, Painter, Rect, Vec2};
use qrcode::{Color, QrCode};

use crate::theme;

/// The modules of `text`'s QR code, true for dark, row by row.
pub struct Qr {
    width: usize,
    dark: Vec<bool>,
}

impl Qr {
    pub fn new(text: &str) -> Option<Self> {
        let code = QrCode::new(text.as_bytes()).ok()?;
        let width = code.width();
        let dark = code.to_colors().iter().map(|c| *c == Color::Dark).collect();
        Some(Self { width, dark })
    }

    /// Paints the code in `rect`, square, with a quiet zone of two modules;
    /// the light modules are white so phones read it, on a black page.
    pub fn paint(&self, painter: &Painter, rect: Rect, time: f64) {
        let side = rect.width().min(rect.height());
        let modules = self.width as f32 + 4.0;
        let unit = (side / modules).floor().max(1.0);
        let size = unit * modules;
        // On whole points, so that each module's edges are sharp.
        let origin = (rect.center() - Vec2::splat(size / 2.0)).round();
        let area = Rect::from_min_size(origin, Vec2::splat(size));
        painter.rect_filled(area, 0.0, theme::WHITE);
        for (i, dark) in self.dark.iter().enumerate() {
            if !dark {
                continue;
            }
            let (x, y) = ((i % self.width) as f32, (i / self.width) as f32);
            let min = origin + Vec2::new(x + 2.0, y + 2.0) * unit;
            painter.rect_filled(
                Rect::from_min_size(min, Vec2::splat(unit)),
                0.0,
                theme::BLACK,
            );
        }
        // A scan line: a band of light grey that moves down and back.
        let t = (time * 0.6).sin() * 0.5 + 0.5;
        let y = area.top() + area.height() * t as f32;
        let band = Rect::from_min_max(
            egui_pos(area.left(), y - unit * 0.5),
            egui_pos(area.right(), y + unit * 0.5),
        );
        painter.rect_filled(band, 0.0, Color32::from_rgba_unmultiplied(94, 162, 255, 60));
    }
}

fn egui_pos(x: f32, y: f32) -> eframe::egui::Pos2 {
    eframe::egui::pos2(x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_address_makes_a_code() {
        // Two placeholder fingerprints, as long as real ones (43 base64url characters).
        let url = format!(
            "https://vitral.sh/receiver/#v=0&a=192.168.1.10:7421&h={},{}",
            "A".repeat(43),
            "B".repeat(43)
        );
        let qr = Qr::new(&url).expect("a code");
        assert_eq!(qr.dark.len(), qr.width * qr.width);
        assert!(qr.dark.iter().any(|d| *d) && qr.dark.iter().any(|d| !*d));
    }
}
