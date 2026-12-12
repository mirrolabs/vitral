// SPDX-License-Identifier: AGPL-3.0-only
//! The choice of language, at the right of the first screen's bar: the
//! language in use, by its name; a click opens the list of all of them,
//! each by its own name, above it.

use eframe::egui::{
    self, Align, CursorIcon, Id, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::texts::Language;
use crate::theme;
use crate::ui::{align, panels};

/// The list's columns, how wide each is, and the height of its lines.
const COLUMNS: usize = 2;
const COLUMN: f32 = 168.0;
const LINE: f32 = 32.0;
/// The room inside the list, and between it and the control.
const PAD: f32 = 12.0;
const GAP: f32 = 8.0;

/// Draws the control, laid from the right of the bar, and the list when
/// open. Returns the language chosen, if another.
pub fn picker(ui: &mut Ui, current: Language) -> Option<Language> {
    let key = ui.make_persistent_id("languages");
    // For pictures of the window: `VITRAL_APP_LANGUAGES` opens the list.
    let was = ui
        .data(|d| d.get_temp::<bool>(key))
        .unwrap_or_else(|| std::env::var_os("VITRAL_APP_LANGUAGES").is_some());
    let font = theme::label(11.0);
    let name = crate::texts::caps(current.name());
    let galley = ui.painter().layout_no_wrap(name, font, theme::DIM);
    // The name, then a small mark that says it opens: 10 either side.
    let size = Vec2::new(10.0 + galley.size().x + 8.0 + 7.0 + 10.0, 26.0);
    let (area, response) = ui.allocate_exact_size(size, Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let color = if was || response.hovered() {
        theme::WHITE
    } else {
        theme::DIM
    };
    let painter = ui.painter();
    let stroke = if was { theme::DIM } else { theme::RULE };
    painter.rect_stroke(area, 0.0, Stroke::new(1.0, stroke), StrokeKind::Inside);
    let middle = area.center().y;
    painter.galley(
        Pos2::new(area.left() + 10.0, middle - galley.size().y / 2.0),
        galley,
        color,
    );
    caret(ui, Pos2::new(area.right() - 10.0 - 7.0, middle), was, color);
    let mut chosen = None;
    let mut elsewhere = false;
    if was {
        let (picked, outside) = list(ui.ctx(), key, area, current);
        chosen = picked;
        elsewhere = outside;
    }
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let open = panels::MenuFrame {
        clicked: response.clicked(),
        elsewhere,
        escape,
        chosen: chosen.is_some(),
    }
    .open_after(was);
    ui.data_mut(|d| d.insert_temp(key, open));
    chosen.filter(|&language| language != current)
}

/// A small triangle of blocks, 7 wide and 4 high, from `left`, centred on
/// its height: pointing up while the list is closed, down while it is open.
fn caret(ui: &Ui, left: Pos2, open: bool, color: egui::Color32) {
    for row in 0..4 {
        let wide = (2 * row + 1) as f32;
        let line = if open { 3 - row } else { row } as f32;
        let block = Rect::from_min_size(
            Pos2::new(left.x + 3.0 - row as f32, (left.y - 2.0).round() + line),
            Vec2::new(wide, 1.0),
        );
        ui.painter().rect_filled(block, 0.0, color);
    }
}

/// The list, above the control `above`, its right edge level with it.
/// Returns the language clicked, and whether the user clicked outside it.
fn list(ctx: &egui::Context, key: Id, above: Rect, current: Language) -> (Option<Language>, bool) {
    let rows = Language::ALL.len().div_ceil(COLUMNS);
    let size = Vec2::new(
        COLUMNS as f32 * COLUMN + 2.0 * PAD,
        rows as f32 * LINE + 2.0 * PAD,
    );
    let at = Pos2::new(above.right() - size.x, above.top() - GAP - size.y);
    let frame = egui::Frame::NONE
        .fill(theme::CELL)
        .stroke(Stroke::new(1.0, theme::DIM))
        .inner_margin(PAD as i8);
    let shown = egui::Area::new(key.with("list"))
        .order(Order::Foreground)
        .fixed_pos(at)
        .show(ctx, |ui| {
            frame
                .show(ui, |ui| {
                    ui.set_width(COLUMNS as f32 * COLUMN - 2.0);
                    let origin = ui.cursor().min;
                    let mut chosen = None;
                    // Down the first column, then down the second.
                    for (i, language) in Language::ALL.into_iter().enumerate() {
                        let (column, row) = (i / rows, i % rows);
                        let rect = Rect::from_min_size(
                            origin + Vec2::new(column as f32 * COLUMN, row as f32 * LINE),
                            Vec2::new(COLUMN - 4.0, LINE),
                        );
                        if item(ui, rect, language, language == current) {
                            chosen = Some(language);
                        }
                    }
                    ui.allocate_rect(
                        Rect::from_min_size(origin, size - Vec2::splat(2.0 * PAD)),
                        Sense::hover(),
                    );
                    chosen
                })
                .inner
        });
    (shown.inner, shown.response.clicked_elsewhere())
}

/// A language of the list at `rect`, by its own name, lighter under the
/// pointer; the one in use after a white block. Returns whether clicked.
fn item(ui: &mut Ui, rect: Rect, language: Language, current: bool) -> bool {
    let response = ui
        .interact(rect, ui.scope_id().with(language.code()), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, 0.0, theme::CELL_HOVER);
    }
    let middle = rect.center().y.round();
    if current {
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(rect.left() + 8.0, middle - 3.0), Vec2::splat(6.0)),
            0.0,
            theme::WHITE,
        );
    }
    let color = if current || response.hovered() {
        theme::WHITE
    } else {
        theme::DIM
    };
    align::text(
        painter,
        Pos2::new(rect.left() + 22.0, middle),
        Align::Min,
        language.name(),
        theme::text(14.0),
        color,
    );
    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_fits_the_smallest_window() {
        // The window is at least 600 high; the bar's control sits about 50
        // above its bottom, the header takes the top 72.
        let rows = Language::ALL.len().div_ceil(COLUMNS);
        let height = rows as f32 * LINE + 2.0 * PAD + GAP;
        assert!(height < 600.0 - 50.0 - 72.0, "{height}");
    }
}
