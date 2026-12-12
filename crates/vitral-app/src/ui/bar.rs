// SPDX-License-Identifier: AGPL-3.0-only
//! The bar at the bottom of the window, below a rule: the screen's buttons,
//! laid from its right end. It stays in sight; what the screen shows
//! scrolls above it.

use eframe::egui::{self, Layout, Pos2, Rect, Stroke, Ui, UiBuilder, Vec2};

use crate::theme;
use crate::ui::widgets;

/// The window's margins around the screen (`app.rs`), which the bar spans.
pub const MARGIN: Vec2 = Vec2::new(40.0, 28.0);
/// How far above the bottom of the screen's area the bar's rule lies: its
/// buttons sit at that bottom, as far from the rule as from the window's
/// edge, inside the area, where they can be drawn and clicked whole.
pub const HEIGHT: f32 = widgets::BUTTON_HEIGHT + 4.0 + MARGIN.y;

/// A screen with the bar: the room above it, and the bar's own.
pub struct Split {
    /// From where the screen is now to the bar's rule.
    pub above: Rect,
    /// The bar, within the screen's area.
    pub bar: Rect,
}

/// Splits what is left of the screen's area, as the window shows it (the
/// whole may be taller), between the room above the bar and the bar.
pub fn split(ui: &Ui) -> Split {
    let area = ui.max_rect();
    let bottom = area.bottom().min(ui.clip_rect().bottom());
    let rule = bottom - HEIGHT;
    let above = Rect::from_min_max(
        Pos2::new(area.left(), ui.cursor().top()),
        Pos2::new(area.right(), rule),
    );
    let bar = Rect::from_min_max(
        Pos2::new(area.left(), rule),
        Pos2::new(area.right(), bottom),
    );
    Split { above, bar }
}

/// Draws the bar and its `buttons`, laid from its right end leftwards;
/// then ends the screen at the bottom of the window, which never scrolls
/// as a whole.
pub fn show<R>(ui: &mut Ui, split: &Split, buttons: impl FnOnce(&mut Ui) -> R) -> R {
    let window = ui.ctx().content_rect();
    let bar = split.bar;
    let full = Rect::from_x_y_ranges(window.x_range(), bar.top()..=window.bottom());
    let painter = ui.painter().with_clip_rect(window);
    painter.rect_filled(full, 0.0, theme::BLACK);
    painter.hline(full.x_range(), bar.top(), Stroke::new(1.0, theme::RULE));
    let layout = Layout::right_to_left(egui::Align::Center);
    let inner = ui
        .scope_builder(UiBuilder::new().max_rect(slot(bar)).layout(layout), buttons)
        .inner;
    ui.advance_cursor_after_rect(Rect::from_min_max(split.above.min, bar.max));
    ui.add_space(-ui.spacing().item_spacing.y);
    inner
}

/// Where the bar's buttons go: below its rule, as far from it as from the
/// window's edge.
fn slot(bar: Rect) -> Rect {
    Rect::from_min_max(Pos2::new(bar.left(), bar.top() + MARGIN.y), bar.max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Context, RawInput};

    #[test]
    fn the_buttons_sit_below_the_rule_within_the_window() {
        let ctx = Context::default();
        theme::apply(&ctx);
        let window = Rect::from_min_size(Pos2::ZERO, Vec2::new(980.0, 600.0));
        let mut placed = None;
        let input = RawInput {
            screen_rect: Some(window),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let split = split(ui);
            let rect = show(ui, &split, |ui| ui.max_rect());
            placed = Some((split, rect));
        });
        // No painter takes the font's pictures.
        output.textures_delta.clear();
        let (split, buttons) = placed.expect("drawn");
        assert!(buttons.top() > split.bar.top());
        assert!(buttons.bottom() <= window.bottom());
        assert_eq!(buttons.right(), split.bar.right());
    }
}
