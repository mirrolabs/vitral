// SPDX-License-Identifier: AGPL-3.0-only
//! Text placed by its capitals: a line of text whose capitals are centred
//! on a given height, as the icons beside it are, rather than its whole
//! line box, which has more room below the baseline than above the
//! capitals and so sits text a little high. On whole pixels.

use eframe::egui::{Align, Color32, FontId, Painter, Pos2, Rect, Vec2};

/// The height of Geist's and Geist Mono's capitals, in ems (`OS/2`
/// `sCapHeight` 710 of 1000).
const CAP_HEIGHT: f32 = 0.71;

/// Draws `text` on one line with its capitals centred on `at.y`, and its
/// left edge, middle or right edge at `at.x` as `x` says; returns where it
/// lies.
pub fn text(
    painter: &Painter,
    at: Pos2,
    x: Align,
    text: &str,
    font: FontId,
    color: Color32,
) -> Rect {
    let size = font.size;
    let galley = painter.layout_no_wrap(text.to_owned(), font, color);
    // The baseline, from the top of the line box.
    let baseline = galley
        .rows
        .first()
        .and_then(|row| row.glyphs.first())
        .map_or(size * 0.92, |glyph| glyph.pos.y);
    let width = galley.size().x;
    let left = match x {
        Align::Min => at.x,
        Align::Center => at.x - width / 2.0,
        Align::Max => at.x - width,
    };
    let top = cap_top(at.y, baseline, size);
    let pixels = painter.pixels_per_point();
    let corner = (Vec2::new(left, top) * pixels).round() / pixels;
    let rect = Rect::from_min_size(Pos2::new(corner.x, corner.y), galley.size());
    painter.galley(rect.min, galley, color);
    rect
}

/// The top of a line box whose capitals are centred on `middle`, for a
/// font `size` large with its baseline `baseline` below the box's top.
fn cap_top(middle: f32, baseline: f32, size: f32) -> f32 {
    middle - (baseline - size * CAP_HEIGHT / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capitals_sit_on_the_middle() {
        // At 20 points with the baseline 18.4 below the top: the capitals
        // run from 4.2 to 18.4, around 11.3.
        let top = cap_top(100.0, 18.4, 20.0);
        let (caps_top, caps_bottom) = (top + 18.4 - 14.2, top + 18.4);
        assert!(((caps_top + caps_bottom) / 2.0 - 100.0).abs() < 1e-4);
    }
}
