// SPDX-License-Identifier: AGPL-3.0-only
//! The window's pieces, in the block style: section labels, headlines,
//! buttons, choosers, statistics and the pairing code.

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Pos2, Rect, Response, Sense, Stroke, StrokeKind,
    TextEdit, Ui, Vec2,
};

use crate::texts::Texts;
use crate::theme;
use crate::ui::align;
use crate::ui::blocks;
use crate::ui::icons;

/// "SHARE": a name in mono capitals, after a block. No number before it: a
/// number reads as a count of screens.
pub fn section_label(ui: &mut Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
    let painter = ui.painter();
    let middle = rect.center().y.round();
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(rect.left(), middle - 3.0), Vec2::splat(6.0)),
        0.0,
        theme::WHITE,
    );
    align::text(
        painter,
        Pos2::new(rect.left() + 14.0, middle),
        Align::Min,
        &crate::texts::caps(text),
        theme::label(12.0),
        theme::DIM,
    );
}

/// A headline, and a dimmed second line under it.
pub fn headline(ui: &mut Ui, first: &str, second: &str, size: f32) {
    ui.label(
        egui::RichText::new(first)
            .font(theme::headline(size))
            .color(theme::WHITE),
    );
    ui.add_space(-size * 0.35);
    ui.label(
        egui::RichText::new(second)
            .font(theme::headline(size))
            .color(theme::FAINT),
    );
}

/// A [`headline`] `size` large, or smaller where its longer line would
/// not fit the width there is (down to seven tenths of it, then it wraps):
/// for lines of any length, such as a computer's name.
pub fn headline_fitted(ui: &mut Ui, first: &str, second: &str, size: f32) {
    let widest = [first, second]
        .iter()
        .map(|line| {
            ui.painter()
                .layout_no_wrap((*line).to_owned(), theme::headline(size), theme::WHITE)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    let fitted = fitted(size, widest, ui.available_width(), size * 0.7);
    headline(ui, first, second, fitted);
}

/// The size at which text `wide` at `size` fits `room`: `size` where it
/// fits, else smaller in proportion, whole, but never under `least`.
pub fn fitted(size: f32, wide: f32, room: f32, least: f32) -> f32 {
    if wide <= room {
        size
    } else {
        (size * room / wide).floor().max(least)
    }
}

/// "← BACK", small, for the way back.
pub fn back(ui: &mut Ui, text: &str) -> Response {
    let rich = egui::RichText::new(format!("←  {}", crate::texts::caps(text)))
        .font(theme::label(12.0))
        .color(theme::DIM);
    ui.add(egui::Label::new(rich).sense(Sense::click()))
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// How tall buttons are.
pub const BUTTON_HEIGHT: f32 = 44.0;

/// A white button with black text: the one thing to do next.
pub fn primary(ui: &mut Ui, text: &str) -> Response {
    let button = egui::Button::new(
        egui::RichText::new(text)
            .color(theme::BLACK)
            .font(theme::headline(15.0)),
    )
    .fill(theme::WHITE)
    .corner_radius(0.0)
    .min_size(Vec2::new(0.0, BUTTON_HEIGHT));
    ui.add(button).on_hover_cursor(CursorIcon::PointingHand)
}

/// A small outlined button beside a line of text, such as Copy: exactly
/// [`SMALL_HEIGHT`] high, so that it sits at the middle of a row of that
/// height with the text (the theme's padding would make it taller, and it
/// would hang below the text).
fn small(ui: &mut Ui, text: &str, width: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, SMALL_HEIGHT), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    let fill = if response.hovered() {
        theme::CELL_HOVER
    } else {
        theme::BLACK
    };
    painter.rect_filled(rect, 0.0, fill);
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, theme::RULE), StrokeKind::Inside);
    align::text(
        painter,
        rect.center(),
        Align::Center,
        text,
        theme::label(11.0),
        theme::WHITE,
    );
    response
}

/// The height of a [`small`] button.
pub const SMALL_HEIGHT: f32 = 24.0;

/// The height of [`segmented`] options.
pub const SEGMENT_HEIGHT: f32 = 32.0;

/// A row `height` tall, whose items sit at its middle: a row is otherwise
/// as tall as a line of text, and an item taller than that sits lower than
/// the others.
pub fn centred_row<R>(ui: &mut Ui, height: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let row = Vec2::new(ui.available_width(), height);
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(row, layout, add).inner
}

/// How long a copy button says it copied, in seconds.
const COPIED_FOR: f64 = 2.0;

/// A small button that puts `text` on the clipboard, to send it to another
/// device by a message, and says for a moment that it did.
pub fn copy_button(ui: &mut Ui, texts: &Texts, text: &str, time: f64) {
    let copied = ui
        .ctx()
        .data(|d| d.get_temp::<f64>(copied_id(text)))
        .is_some_and(|at| time - at < COPIED_FOR);
    let word = if copied { texts.copied } else { texts.copy };
    if small(ui, word, copy_width(ui, texts)).clicked() {
        copy(ui, text, time);
    }
}

/// The width of [`copy_button`]: as wide as the longer of its two words,
/// and 12 points either side. A button that grew as it said it copied
/// moved what is beside it.
pub fn copy_width(ui: &Ui, texts: &Texts) -> f32 {
    let font = theme::label(11.0);
    let widest = [texts.copy, texts.copied]
        .iter()
        .map(|w| {
            ui.painter()
                .layout_no_wrap((*w).to_owned(), font.clone(), theme::WHITE)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    (widest + 2.0 * 12.0).round()
}

/// Puts `text` on the clipboard, and has its copy button say so for a
/// moment.
pub fn copy(ui: &Ui, text: &str, time: f64) {
    ui.ctx().copy_text(text.to_owned());
    ui.ctx().data_mut(|d| d.insert_temp(copied_id(text), time));
}

/// Where the time `text` was last copied is kept.
fn copied_id(text: &str) -> egui::Id {
    egui::Id::unique(("copied", text))
}

/// An outlined button, for the other things to do.
pub fn secondary(ui: &mut Ui, text: &str) -> Response {
    let button = egui::Button::new(egui::RichText::new(text).color(theme::WHITE))
        .fill(theme::BLACK)
        .stroke(Stroke::new(1.0, theme::RULE))
        .corner_radius(0.0)
        .min_size(Vec2::new(0.0, BUTTON_HEIGHT));
    ui.add(button).on_hover_cursor(CursorIcon::PointingHand)
}

/// Options side by side in cells that share their borders; the chosen one
/// is white.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        // Exactly SEGMENT_HEIGHT high, to sit at the middle of a row.
        ui.spacing_mut().button_padding.y = 6.0;
        for (option, text) in options {
            let chosen = *value == *option;
            let rich = egui::RichText::new(*text)
                .font(theme::label(12.5))
                .color(if chosen { theme::BLACK } else { theme::DIM });
            let button = egui::Button::new(rich)
                .fill(if chosen { theme::WHITE } else { theme::BLACK })
                .stroke(Stroke::new(1.0, theme::RULE))
                .corner_radius(0.0)
                .min_size(Vec2::new(0.0, SEGMENT_HEIGHT));
            if ui
                .add(button)
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                *value = *option;
            }
        }
    });
}

/// Options side by side, as [`segmented`], drawn at a given place: their
/// right edge at `right`, centred on its height. Returns the option chosen
/// by a click, if any.
pub fn segmented_at<T: PartialEq + Copy>(
    ui: &mut Ui,
    right: Pos2,
    value: T,
    options: &[(T, &str)],
) -> Option<T> {
    let mut x = right.x;
    let mut chosen = None;
    for (index, (option, text)) in options.iter().enumerate().rev() {
        let on = *option == value;
        let width = segment_width(ui, text);
        let rect = Rect::from_min_max(
            Pos2::new(x - width, right.y - SEGMENT_HEIGHT / 2.0),
            Pos2::new(x, right.y + SEGMENT_HEIGHT / 2.0),
        );
        x -= width;
        let id = ui
            .scope_id()
            .with(("segment", index, right.x as i32, right.y as i32));
        let response = ui
            .interact(rect, id, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let painter = ui.painter();
        let fill = if on {
            theme::WHITE
        } else if response.hovered() {
            theme::CELL_HOVER
        } else {
            theme::BLACK
        };
        painter.rect_filled(rect, 0.0, fill);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, theme::RULE), StrokeKind::Inside);
        let color = if on { theme::BLACK } else { theme::DIM };
        align::text(
            painter,
            rect.center(),
            Align::Center,
            text,
            theme::label(12.5),
            color,
        );
        if response.clicked() && !on {
            chosen = Some(*option);
        }
    }
    chosen
}

/// The width of an option of [`segmented_at`] that says `text`: the
/// words, and 16 points either side, on whole points.
pub fn segment_width(ui: &Ui, text: &str) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), theme::label(12.5), theme::DIM);
    (galley.size().x + 32.0).round()
}

/// A problem, said plainly in a cell: the warning in blocks, what
/// happened, what to do, and below, small, the program's own words.
pub fn notice(ui: &mut Ui, title: &str, body: &str, words: &str) {
    egui::Frame::new()
        .fill(theme::CELL)
        .stroke(Stroke::new(1.0, theme::RULE))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                blocks::icon(ui.painter(), &icons::WARNING, rect, theme::WARN);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(
                        egui::RichText::new(title)
                            .font(theme::headline(15.0))
                            .color(theme::WHITE),
                    );
                    ui.label(
                        egui::RichText::new(body)
                            .font(theme::text(13.5))
                            .color(theme::DIM),
                    );
                    if !words.is_empty() {
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(words)
                                .font(theme::label(10.5))
                                .color(theme::FAINT),
                        );
                    }
                });
            });
        });
}

/// The six digits a new device shows, typed into six boxes in large mono
/// figures; the next box to fill is outlined in white. Returns true when the
/// six are typed and Enter is pressed.
pub fn code_entry(ui: &mut Ui, code: &mut String) -> bool {
    let (box_side, gap) = (56.0, 8.0);
    let width = 6.0 * box_side + 5.0 * gap + 14.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 68.0), Sense::hover());
    // Capture typing via an invisible TextEdit with its own caret and selection
    // disabled so no stray 1px egui cursor ever blinks inside the digit boxes.
    let response = ui
        .scope(|ui| {
            let visuals = ui.visuals_mut();
            visuals.text_cursor.stroke = Stroke::NONE;
            visuals.text_cursor.blink = false;
            visuals.selection.bg_fill = Color32::TRANSPARENT;
            visuals.selection.stroke = Stroke::NONE;
            let edit = TextEdit::singleline(code)
                .font(theme::label(1.0))
                .text_color(Color32::TRANSPARENT)
                .char_limit(6)
                .frame(egui::Frame::NONE);
            ui.put(rect, edit)
        })
        .inner;
    response.request_focus();
    code.retain(|c| c.is_ascii_digit());
    let digits: Vec<char> = code.chars().collect();
    let painter = ui.painter();
    for i in 0..6 {
        // A wider gap in the middle, as the device shows "123 456".
        let x = rect.left() + i as f32 * (box_side + gap) + if i >= 3 { 14.0 } else { 0.0 };
        let cell = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(box_side, 68.0));
        let next = i == digits.len();
        painter.rect_filled(cell, 0.0, theme::BLACK);
        let stroke = if next {
            Stroke::new(1.5, theme::WHITE)
        } else {
            Stroke::new(1.0, theme::RULE)
        };
        painter.rect_stroke(cell, 0.0, stroke, StrokeKind::Inside);
        if let Some(d) = digits.get(i) {
            painter.text(
                cell.center(),
                Align2::CENTER_CENTER,
                d,
                theme::label(34.0),
                theme::WHITE,
            );
        } else if next && (ui.input(|i| i.time) * 2.0) as i64 % 2 == 0 {
            // The caret: a block that blinks.
            let caret =
                Rect::from_center_size(cell.center() + Vec2::new(0.0, 14.0), Vec2::new(18.0, 3.0));
            painter.rect_filled(caret, 0.0, theme::WHITE);
        }
    }
    digits.len() == 6 && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

/// The pairing code a receiver shows: six large white figures in boxes,
/// three and three.
pub fn code_display(ui: &mut Ui, code: &str) {
    let (box_side, gap) = (72.0, 10.0);
    let width = 6.0 * box_side + 5.0 * gap + 18.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 92.0), Sense::hover());
    let painter = ui.painter();
    for (i, d) in code.chars().take(6).enumerate() {
        let x = rect.left() + i as f32 * (box_side + gap) + if i >= 3 { 18.0 } else { 0.0 };
        let cell = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(box_side, 92.0));
        painter.rect_filled(cell, 0.0, theme::CELL);
        painter.rect_stroke(cell, 0.0, Stroke::new(1.0, theme::DIM), StrokeKind::Inside);
        painter.text(
            cell.center(),
            Align2::CENTER_CENTER,
            d,
            theme::label(46.0),
            theme::WHITE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::fitted;

    #[test]
    fn what_fits_keeps_its_size() {
        assert_eq!(fitted(44.0, 500.0, 540.0, 30.8), 44.0);
        assert_eq!(fitted(44.0, 540.0, 540.0, 30.8), 44.0);
    }

    #[test]
    fn what_does_not_fit_gets_smaller_in_proportion() {
        assert_eq!(fitted(44.0, 600.0, 540.0, 30.8), 39.0);
    }

    #[test]
    fn it_never_gets_smaller_than_the_least() {
        assert_eq!(fitted(24.0, 1000.0, 240.0, 14.0), 14.0);
    }
}
