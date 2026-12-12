// SPDX-License-Identifier: AGPL-3.0-only
//! The large choices of the first screen: cells side by side that share
//! their borders, each with its number in faint mono, its picture, its
//! title and its sentence. The one under the pointer lights up: its ground,
//! its border, its number and its picture, and its arrow steps forward.

use eframe::egui::{
    Align2, Color32, CursorIcon, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::theme;
use crate::ui::blocks::{self, Icon};

/// The room around a cell's content.
const PAD: f32 = 28.0;
/// The side of a cell's picture.
const PICTURE: f32 = 48.0;
/// The room kept on the right of a cell's sentence, for its arrow.
const ARROW_ROOM: f32 = 44.0;

/// A choice: its picture, its title and its sentence.
pub struct Cell<'a> {
    pub icon: &'a Icon,
    pub title: &'a str,
    pub body: &'a str,
}

/// Draws `cells` side by side across the width of `ui`, `height` tall;
/// returns the index of the one clicked, if any.
pub fn row(ui: &mut Ui, cells: &[Cell<'_>], height: f32) -> Option<usize> {
    let size = Vec2::new(ui.available_width(), height);
    let (whole, _) = ui.allocate_exact_size(size, Sense::hover());
    let places = places(whole, cells.len());
    // The titles line up: the room under them is the longest sentence's.
    let room = cells
        .iter()
        .zip(&places)
        .map(|(cell, rect)| body(ui.painter(), cell.body, rect.width()).size().y)
        .fold(0.0, f32::max);
    let mut clicked = None;
    let mut borders = Vec::new();
    for (index, (cell, &rect)) in cells.iter().zip(&places).enumerate() {
        let response = ui
            .interact(rect, ui.scope_id().with(("choice", index)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let lit = response.hovered();
        paint(ui.painter(), rect, index, cell, room, lit);
        borders.push((rect, lit));
        if response.clicked() {
            clicked = Some(index);
        }
    }
    // The borders after every ground, the lit one's over its neighbours'.
    borders.sort_by_key(|(_, lit)| *lit);
    for (rect, lit) in borders {
        let color = if lit { theme::DIM } else { theme::RULE };
        ui.painter()
            .rect_stroke(rect, 0.0, Stroke::new(1.0, color), StrokeKind::Inside);
    }
    clicked
}

/// Where `count` cells side by side across `whole` go: as wide as one
/// another, neighbours overlapping by a pixel, so that the border between
/// two is one line; the last ends at the right of `whole`.
fn places(whole: Rect, count: usize) -> Vec<Rect> {
    let n = count.max(1) as f32;
    let width = ((whole.width() + n - 1.0) / n).round();
    (0..count)
        .map(|index| {
            let left = whole.left() + index as f32 * (width - 1.0);
            let right = if index + 1 == count {
                whole.right()
            } else {
                left + width
            };
            Rect::from_x_y_ranges(left..=right, whole.y_range())
        })
        .collect()
}

/// A cell's ground and content, lit or not; `room` is the height kept
/// under its title for the sentence.
fn paint(painter: &Painter, rect: Rect, index: usize, cell: &Cell<'_>, room: f32, lit: bool) {
    let painter = painter.with_clip_rect(rect);
    let (ground, tone) = if lit {
        (theme::CELL_HOVER, theme::WHITE)
    } else {
        (theme::CELL, theme::DIM)
    };
    painter.rect_filled(rect, 0.0, ground);
    let picture = Rect::from_min_size(rect.min + Vec2::splat(PAD), Vec2::splat(PICTURE));
    blocks::icon(&painter, cell.icon, picture, tone);
    painter.text(
        Pos2::new(rect.right() - PAD, rect.top() + PAD),
        Align2::RIGHT_TOP,
        format!("{:02}", index + 1),
        theme::label(12.0),
        if lit { theme::WHITE } else { theme::FAINT },
    );
    let top = rect.bottom() - PAD - room;
    painter.text(
        Pos2::new(rect.left() + PAD, top - 10.0),
        Align2::LEFT_BOTTOM,
        cell.title,
        theme::headline(24.0),
        theme::WHITE,
    );
    let sentence = body(&painter, cell.body, rect.width());
    painter.galley(Pos2::new(rect.left() + PAD, top), sentence, theme::DIM);
    let tip = Pos2::new(rect.right() - PAD - 16.0, rect.bottom() - PAD - 8.0);
    arrow(&painter, tip, tone, lit);
}

/// A cell's sentence, laid out within a cell `width` wide.
fn body(painter: &Painter, text: &str, width: f32) -> std::sync::Arc<eframe::egui::Galley> {
    painter.layout(
        text.to_owned(),
        theme::text(14.0),
        theme::DIM,
        width - 2.0 * PAD - ARROW_ROOM,
    )
}

/// A right arrow of blocks, which steps forward when `on`.
fn arrow(painter: &Painter, at: Pos2, color: Color32, on: bool) {
    let shift = if on { 4.0 } else { 0.0 };
    let unit = 3.0;
    let cells = [
        (0, 2),
        (1, 2),
        (2, 2),
        (3, 2),
        (4, 2),
        (3, 1),
        (3, 3),
        (2, 0),
        (2, 4),
    ];
    for (x, y) in cells {
        let min = at + Vec2::new(shift + x as f32 * unit, (y as f32 - 2.0) * unit);
        painter.rect_filled(Rect::from_min_size(min, Vec2::splat(unit)), 0.0, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(width: f32) -> Rect {
        Rect::from_min_size(Pos2::new(40.0, 100.0), Vec2::new(width, 270.0))
    }

    #[test]
    fn neighbours_share_the_border_between_them() {
        let places = places(whole(960.0), 2);
        assert_eq!(places.len(), 2);
        assert_eq!(places[1].left(), places[0].right() - 1.0);
    }

    #[test]
    fn the_cells_span_the_whole_width_and_height() {
        for width in [900.0, 960.0, 961.0] {
            let whole = whole(width);
            let places = places(whole, 2);
            assert_eq!(places[0].left(), whole.left());
            assert_eq!(places[1].right(), whole.right());
            assert!(places.iter().all(|p| p.y_range() == whole.y_range()));
            assert!((places[0].width() - places[1].width()).abs() <= 1.0);
        }
    }

    #[test]
    fn no_cells_have_no_places() {
        assert!(places(whole(960.0), 0).is_empty());
    }
}
