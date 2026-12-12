// SPDX-License-Identifier: AGPL-3.0-only
//! The illustration's column at the right of a screen: a rule on its left,
//! out to the window's edge, and a large drawing in blocks at its middle,
//! alive where it says so: a line steps down its screen a block at a time,
//! still where animations are off.

use eframe::egui::{Align2, Color32, Painter, Pos2, Rect, Stroke, Ui, Vec2};

use crate::motion;
use crate::theme;
use crate::ui::bar::{self, Split};
use crate::ui::{blocks, icons};

/// The width of the column, out to the window's edge.
pub const COLUMN: f32 = 360.0;
/// The side of the drawing.
const SIDE: f32 = 192.0;
/// The drawing's grey, and the grey of its screen's line and of the trace
/// it leaves.
const BODY: Color32 = Color32::from_gray(44);
const LINE: Color32 = Color32::from_gray(210);
const TRACE: Color32 = Color32::from_gray(52);

/// A screen with the column, from `start`, where the screen began, to the
/// bar: the room on its left for what the screen says, and the column.
pub fn split(ui: &Ui, start: f32, split: &Split) -> (Rect, Rect) {
    let window = ui.ctx().content_rect();
    let left = split.above.right() + bar::MARGIN.x - COLUMN;
    let mut room = split.above;
    room.set_right(left - bar::MARGIN.x);
    // The header's rule is 48 under its top (`home::header`).
    let column = Rect::from_min_max(
        Pos2::new(left, start + 48.0),
        Pos2::new(window.right(), split.above.bottom()),
    );
    (room, column)
}

/// Draws the column's rule; returns a painter for it, the drawing's place
/// and where a caption under it goes.
pub fn frame(ui: &Ui, column: Rect) -> (Painter, Rect, Pos2) {
    let painter = ui.painter().with_clip_rect(ui.ctx().content_rect());
    painter.vline(
        column.left(),
        column.y_range(),
        Stroke::new(1.0, theme::RULE),
    );
    let rect = Rect::from_center_size(column.center() - Vec2::new(0.0, 16.0), Vec2::splat(SIDE));
    let caption = Pos2::new(column.center().x, rect.bottom() + 8.0);
    (painter, rect, caption)
}

/// A caption under the drawing, in small grey capitals.
pub fn caption(painter: &Painter, at: Pos2, text: &str) {
    painter.text(
        at,
        Align2::CENTER_TOP,
        crate::texts::caps(text),
        theme::label(11.0),
        theme::DIM,
    );
}

/// The monitor that sends to the right, alive: a line sweeps down its
/// screen, over a few faint blocks of a picture.
pub fn monitor(painter: &Painter, rect: Rect, time: f64) {
    blocks::icon(painter, &icons::SHARE, rect, BODY);
    let block = grid(painter, rect);
    for (x, y) in [(5, 8), (9, 10), (11, 6), (6, 12), (4, 6)] {
        block(x, y, 1, Color32::from_gray(36));
    }
    // The screen's inside: columns 3 to 13, rows 5 to 13 of the icon.
    sweep(&block, (4, 9), (5, 9), line(time, true));
}

/// What the laptop of receiving shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Laptop {
    /// Not receiving: its line stands still.
    Still,
    /// Waiting for a computer: its line sweeps down.
    Waiting,
    /// Showing another computer's screen: its window lit.
    Showing,
}

/// The laptop of receiving, as `state` says.
pub fn laptop(painter: &Painter, rect: Rect, time: f64, state: Laptop) {
    blocks::icon(painter, &icons::RECEIVE, rect, BODY);
    let block = grid(painter, rect);
    if state == Laptop::Showing {
        // The window on its screen: rows 8 to 12, columns 7 to 14.
        for y in [8, 9, 11, 12] {
            block(7, y, 8, LINE);
        }
        block(7, 10, 2, LINE);
        block(9, 10, 4, TRACE);
        block(13, 10, 2, LINE);
        return;
    }
    // The screen's inside: columns 5 to 18, rows 6 to 14 of the icon.
    let at = line(time, state == Laptop::Waiting);
    sweep(&block, (5, 14), (6, 9), at);
}

/// Which of a screen's rows its line is on, from 0: stepping down every
/// 0.3 s where it moves and animations are on, else the third.
fn line(time: f64, moving: bool) -> usize {
    if moving && motion::wanted() {
        (time / 0.3) as usize
    } else {
        2
    }
}

/// A line across a screen's inside, `columns` (first, count) wide and
/// `rows` (first, count) tall, on its row `at` (wrapping), and the trace
/// it leaves on the row above.
fn sweep(
    block: &impl Fn(usize, usize, usize, Color32),
    (x, width): (usize, usize),
    (top, rows): (usize, usize),
    at: usize,
) {
    let row = top + at % rows;
    if row > top {
        block(x, row - 1, width, TRACE);
    }
    block(x, row, width, LINE);
}

/// Paints blocks of a drawing in `rect`, on its grid of 24 by 24, on whole
/// pixels as `blocks::icon` lays them: at a column and a row, so many
/// blocks wide.
fn grid(painter: &Painter, rect: Rect) -> impl Fn(usize, usize, usize, Color32) + '_ {
    let pixels = painter.pixels_per_point();
    let unit = (rect.width() / 24.0 * pixels).round().max(1.0) / pixels;
    let corner = (rect.min.to_vec2() * pixels).round() / pixels;
    move |x, y, w, color| {
        let min = Pos2::new(corner.x + x as f32 * unit, corner.y + y as f32 * unit);
        painter.rect_filled(
            Rect::from_min_size(min, Vec2::new(w as f32, 1.0) * unit),
            0.0,
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_stands_still_where_it_does_not_move() {
        assert_eq!(line(12.3, false), 2);
    }

    #[test]
    fn the_line_steps_a_row_every_three_tenths_of_a_second() {
        if motion::wanted() {
            assert_eq!(line(0.0, true), 0);
            assert_eq!(line(0.31, true), 1);
            assert_eq!(line(0.95, true), 3);
        }
    }
}
