// SPDX-License-Identifier: AGPL-3.0-only
//! The notice that Vitral's GNOME Shell extension waits for GNOME to load it
//! ([`crate::gnome_extension`]): in a cell at the foot of the window, a
//! white dot, a title that says what the step is for, and the step, to
//! restart or log out once. At the bottom right corner of the first screen
//! and the guide; elsewhere, once a device asked for the windows, where the
//! report's notice shows. It stays until a click on it, or Escape, closes
//! it for good.

use eframe::egui::{self, Align2, Sense, Stroke, Vec2};

use crate::texts::Texts;
use crate::theme;

/// The widest the notice grows before its words wrap, in points.
const WIDTH: f32 = 520.0;

/// Draws the notice, at the bottom right corner where the foot of the
/// screen is `free`, else at the middle; true once a click on it, or
/// Escape, closed it.
pub fn notice(ctx: &egui::Context, texts: &Texts, free: bool) -> bool {
    let frame = egui::Frame::NONE
        .fill(theme::CELL)
        .stroke(Stroke::new(1.0, theme::RULE))
        .inner_margin(egui::Margin::same(14));
    let (anchor, offset) = if free {
        (Align2::RIGHT_BOTTOM, Vec2::new(-40.0, -28.0))
    } else {
        (Align2::CENTER_BOTTOM, Vec2::new(0.0, -72.0))
    };
    let (title, body) = texts.gnome_extension;
    let shown = egui::Area::new(egui::Id::unique("vitral gnome extension"))
        .order(egui::Order::Foreground)
        .anchor(anchor, offset)
        .sense(Sense::click())
        .show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.set_max_width(WIDTH);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                    let square = egui::Rect::from_center_size(rect.center(), Vec2::splat(8.0));
                    ui.painter().rect_filled(square, 0.0, theme::WHITE);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        let line = |text: &str, font, colour| {
                            egui::Label::new(egui::RichText::new(text).font(font).color(colour))
                                .wrap()
                                .selectable(false)
                        };
                        ui.add(line(title, theme::headline(14.0), theme::WHITE));
                        ui.add(line(body, theme::text(13.0), theme::DIM));
                    });
                });
            });
        });
    let response = shown
        .response
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let escape = ctx.input(|input| input.key_pressed(egui::Key::Escape));
    response.clicked() || escape
}
