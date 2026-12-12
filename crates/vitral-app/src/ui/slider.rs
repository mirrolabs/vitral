// SPDX-License-Identifier: AGPL-3.0-only
//! The pieces of a device's settings' sliders ([`super::settings`]): a
//! small option, such as Auto, and a slider that follows the hand.

use eframe::egui::{Align, CursorIcon, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::theme;
use crate::ui::align;

/// A small option that is white while on; true when clicked.
pub(super) fn toggle(ui: &mut Ui, rect: Rect, id: Id, text: &str, on: bool) -> bool {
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
    align::text(
        painter,
        rect.center(),
        Align::Center,
        &crate::texts::caps(text),
        theme::label(11.0),
        if on { theme::BLACK } else { theme::DIM },
    );
    response.clicked()
}

/// A slider along `track`, at its middle height, from the first of
/// `stops` to the last: on the stops themselves, or every `step` between
/// them. While dragged, the value follows the hand; returns it, and
/// whether the slider was just let go or clicked.
pub(super) fn slider(
    ui: &mut Ui,
    track: Rect,
    id: Id,
    value: f32,
    stops: &[f32],
    step: Option<f32>,
) -> (f32, bool) {
    let (min, max) = (stops[0], stops[stops.len() - 1]);
    let response = ui
        .interact(
            track.expand2(Vec2::new(8.0, 8.0)),
            id,
            Sense::click_and_drag(),
        )
        .on_hover_cursor(CursorIcon::ResizeHorizontal);
    let pressed = response.dragged() || response.is_pointer_button_down_on();
    let released = response.drag_stopped() || response.clicked();
    let mut current = value;
    if pressed || released {
        current = match response.interact_pointer_pos() {
            Some(pointer) => {
                let share = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
                snap(min + share * (max - min), stops, step)
            }
            // Let go: where the hand left it.
            None => ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(value),
        };
        ui.data_mut(|d| d.insert_temp(id, current));
    }
    if released {
        ui.data_mut(|d| d.remove::<f32>(id));
    }
    // The track, a rule two points thick; white up to the value; the
    // stops as small blocks; a square thumb. On whole points.
    let painter = ui.painter();
    let y = track.center().y.round();
    let x = (track.left() + (current - min) / (max - min) * track.width()).round();
    let bar = |from: f32, to: f32, color| {
        let rect = Rect::from_min_max(Pos2::new(from, y - 1.0), Pos2::new(to, y + 1.0));
        painter.rect_filled(rect, 0.0, color);
    };
    bar(track.left(), track.right(), theme::RULE);
    bar(track.left(), x, theme::WHITE);
    if step.is_none() {
        for stop in stops {
            let sx = (track.left() + (stop - min) / (max - min) * track.width()).round();
            let tone = if *stop <= current {
                theme::WHITE
            } else {
                theme::FAINT
            };
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(sx, y), Vec2::splat(4.0)),
                0.0,
                tone,
            );
        }
    }
    let size = if pressed || response.hovered() {
        16.0
    } else {
        12.0
    };
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(x, y), Vec2::splat(size)),
        0.0,
        theme::WHITE,
    );
    (current, released)
}

/// `raw` on the nearest of `stops`, or on a multiple of `step`.
pub(super) fn snap(raw: f32, stops: &[f32], step: Option<f32>) -> f32 {
    match step {
        Some(step) => (raw / step).round() * step,
        None => stops
            .iter()
            .copied()
            .min_by(|a, b| (a - raw).abs().total_cmp(&(b - raw).abs()))
            .unwrap_or(raw),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_snap_to_stops_or_steps() {
        assert_eq!(snap(160.0, &[100.0, 150.0, 175.0], None), 150.0);
        assert_eq!(snap(163.0, &[50.0, 300.0], Some(10.0)), 160.0);
    }
}
