// SPDX-License-Identifier: AGPL-3.0-only
//! The left of the sharing screen: the QR code, large, with one line that
//! says what to do with it and, small under it, the address it holds with
//! the button that copies it; or the computer the screen is sent to. And
//! the question for the code a new device shows, over everything.

use eframe::egui::{
    self, Align, CursorIcon, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};

use crate::share::{Sharing, Target};
use crate::texts::Texts;
use crate::theme;
use crate::ui::{align, blocks, icons, widgets};

/// The largest the QR code's box gets, and the room inside it.
pub const QR: f32 = 360.0;
const QUIET: f32 = 20.0;

/// Draws the column, as wide as `ui` is.
pub fn column(ui: &mut Ui, texts: &Texts, sharing: &Sharing, time: f64) {
    if sharing.target == Target::Computer {
        computer(ui, texts, sharing);
        return;
    }
    let side = ui.available_width().min(QR).floor();
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, theme::RULE), StrokeKind::Inside);
    match &sharing.qr {
        Some(qr) => qr.paint(&painter, rect.shrink(QUIET), time),
        None => blocks::spinner(&painter, rect.center(), 30.0, time),
    }
    ui.add_space(16.0);
    let (line, _) = ui.allocate_exact_size(Vec2::new(side, 24.0), Sense::hover());
    align::text(
        ui.painter(),
        line.left_center(),
        Align::Min,
        texts.scan,
        theme::text(16.0),
        theme::WHITE,
    );
    if let Some(address) = &sharing.address {
        ui.add_space(8.0);
        address_row(ui, texts, address, side, time);
    }
}

/// "or open", the address, as much of it as fits, and Copy. The address
/// goes to the clipboard, to send to a device by a message: by its button,
/// or by clicking it, which copies it whole although it is shown cut.
fn address_row(ui: &mut Ui, texts: &Texts, address: &str, width: f32, time: f64) {
    let (row, _) = ui.allocate_exact_size(Vec2::new(width, widgets::SMALL_HEIGHT), Sense::hover());
    let painter = ui.painter().clone();
    let middle = row.center().y.round();
    let words = align::text(
        &painter,
        Pos2::new(row.left(), middle),
        Align::Min,
        texts.or_open,
        theme::label(11.0),
        theme::FAINT,
    );
    // Copy at the right end, level with the code's box.
    let copy = Rect::from_min_max(
        Pos2::new(row.right() - widgets::copy_width(ui, texts), row.top()),
        row.max,
    );
    let start = words.right() + 8.0;
    let shown = fitted(&painter, address, copy.left() - 12.0 - start);
    let wide = painter
        .layout_no_wrap(shown.clone(), theme::label(12.0), theme::DIM)
        .size()
        .x;
    let at = Rect::from_min_size(Pos2::new(start, row.top()), Vec2::new(wide, row.height()));
    let link = ui
        .interact(at, ui.make_persistent_id("address"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let color = if link.hovered() {
        theme::WHITE
    } else {
        theme::DIM
    };
    align::text(
        &painter,
        Pos2::new(start, middle),
        Align::Min,
        &shown,
        theme::label(12.0),
        color,
    );
    if link.on_hover_text(address).clicked() {
        widgets::copy(ui, address, time);
    }
    ui.scope_builder(UiBuilder::new().max_rect(copy), |ui| {
        widgets::copy_button(ui, texts, address, time);
    });
}

/// `text` whole where it fits `room` in the address's font, else cut with
/// an ellipsis.
fn fitted(painter: &egui::Painter, text: &str, room: f32) -> String {
    let wide = |t: &str| {
        painter
            .layout_no_wrap(t.to_owned(), theme::label(12.0), theme::DIM)
            .size()
            .x
    };
    let mut keep = text.chars().count();
    let mut shown = text.to_owned();
    while keep > 1 && wide(&shown) > room {
        keep -= 1;
        shown = shorten(text, keep);
    }
    shown
}

/// Sending to a computer: its address, and a device.
fn computer(ui: &mut Ui, texts: &Texts, sharing: &Sharing) {
    widgets::section_label(ui, texts.sending_to);
    ui.add_space(8.0);
    let address = sharing.address.as_deref().unwrap_or_default();
    ui.label(RichText::new(address).font(theme::label(26.0)));
    ui.add_space(16.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(192.0), Sense::hover());
    let color = if sharing.live() {
        blocks::BLUE
    } else {
        theme::FAINT
    };
    blocks::icon(ui.painter(), &icons::DEVICE, rect, color);
}

/// The question for the code a new device shows, over everything.
pub fn pairing(ctx: &egui::Context, texts: &Texts, sharing: &mut Sharing) {
    let modal = egui::Modal::new(egui::Id::unique("vitral-pairing"))
        .backdrop_color(egui::Color32::from_black_alpha(200))
        .frame(
            egui::Frame::NONE
                .fill(theme::CELL)
                .stroke(Stroke::new(1.0, theme::DIM))
                .inner_margin(32),
        );
    let shown = modal.show(ctx, |ui| {
        ui.set_width(440.0);
        widgets::section_label(ui, texts.pair_label);
        ui.add_space(10.0);
        ui.label(RichText::new(texts.pair_title).font(theme::headline(22.0)));
        ui.label(RichText::new(texts.pair_body).color(theme::DIM));
        ui.add_space(18.0);
        let entered = widgets::code_entry(ui, &mut sharing.code);
        ui.add_space(18.0);
        let mut allow = entered;
        let mut dismiss = false;
        ui.horizontal(|ui| {
            allow |= widgets::primary(ui, texts.allow).clicked();
            dismiss = widgets::secondary(ui, texts.ignore).clicked();
        });
        (allow, dismiss)
    });
    let (allow, dismiss) = shown.inner;
    let complete = sharing.code.len() == 6;
    if allow && complete {
        sharing.submit_code();
    } else if dismiss || shown.should_close() {
        sharing.asking = false;
    }
}

/// `text` cut to `max` characters, with an ellipsis.
fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let head: String = text.chars().take(max - 1).collect();
    format!("{head}…")
}

#[cfg(test)]
mod tests {
    use super::shorten;

    #[test]
    fn a_long_address_is_cut_with_an_ellipsis() {
        assert_eq!(shorten("https://a.b/c", 40), "https://a.b/c");
        assert_eq!(shorten("https://vitral.example/receiver", 10), "https://v…");
    }
}
