// SPDX-License-Identifier: AGPL-3.0-only
//! Vitral's identity in blocks: the logo, pixel icons, and a quiet field of
//! blocks that drifts behind the window.

use eframe::egui::{self, Color32, Mesh, Painter, Pos2, Rect, Shape, Vec2};

use crate::theme;

/// The logo's blue half.
pub const BLUE: Color32 = Color32::from_rgb(94, 162, 255);

/// The logo: a "V" of 7 by 7 blocks, its left arm blue, its right arm white.
const LOGO_BLUE: [(u8, u8); 13] = [
    (0, 0),
    (1, 0),
    (0, 1),
    (1, 1),
    (1, 2),
    (2, 2),
    (1, 3),
    (2, 3),
    (2, 4),
    (3, 4),
    (2, 5),
    (3, 5),
    (3, 6),
];
const LOGO_WHITE: [(u8, u8); 10] = [
    (5, 0),
    (6, 0),
    (5, 1),
    (6, 1),
    (4, 2),
    (5, 2),
    (4, 3),
    (5, 3),
    (4, 4),
    (4, 5),
];

/// The logo's blocks: the blue arm's, or the white arm's.
pub fn logo_blocks(blue: bool) -> impl Iterator<Item = (usize, usize)> {
    let arm: &[(u8, u8)] = if blue { &LOGO_BLUE } else { &LOGO_WHITE };
    arm.iter().map(|&(x, y)| (usize::from(x), usize::from(y)))
}

/// Paints the unframed 7 by 7 block "V" mark at `at`, `size` wide.
pub fn logo(painter: &Painter, at: Pos2, size: f32) {
    let unit = size / 7.0;
    let block_size = unit * 0.82;
    let gap = (unit - block_size) * 0.5;
    let block_r = (unit * 0.18).max(0.5);
    let block = |(x, y): (u8, u8), color| {
        let min = at + Vec2::new(f32::from(x) * unit + gap, f32::from(y) * unit + gap);
        painter.rect_filled(
            Rect::from_min_size(min, Vec2::splat(block_size)),
            block_r,
            color,
        );
    };
    LOGO_BLUE.iter().for_each(|&b| block(b, BLUE));
    LOGO_WHITE.iter().for_each(|&b| block(b, theme::WHITE));
}

/// A pixel icon: rows of a 24 by 24 grid, '#' for a block ([`super::icons`]).
pub type Icon = [&'static str; 24];

/// Paints `icon` in `rect`, in `color`: each run of blocks in a row as one
/// rectangle, with hard edges (no smoothing, which would fade blocks of a
/// pixel or two), on whole pixels.
pub fn icon(painter: &Painter, icon: &Icon, rect: Rect, color: Color32) {
    // A block is a whole number of pixels, at least one.
    let pixels = painter.pixels_per_point();
    let unit = (rect.width().min(rect.height()) / 24.0 * pixels)
        .round()
        .max(1.0)
        / pixels;
    let corner = (rect.min.to_vec2() * pixels).round() / pixels;
    let corner = Pos2::new(corner.x, corner.y);
    let mut mesh = Mesh::default();
    for (y, row) in icon.iter().enumerate() {
        for (start, length) in runs(row) {
            let min = corner + Vec2::new(start as f32, y as f32) * unit;
            let size = Vec2::new(length as f32, 1.0) * unit;
            mesh.add_colored_rect(Rect::from_min_size(min, size), color);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// Paints the pixel icon `rows` (a grid of any size, '#' for a block) with
/// the middle of its blocks, not of its grid, at `centre`: optically
/// centred, whatever room the drawing leaves around it. A block is `unit`
/// points, rounded to whole pixels, and lands on whole pixels.
pub fn centred(painter: &Painter, rows: &[&str], centre: Pos2, unit: f32, color: Color32) {
    let Some((min, max)) = ink(rows) else {
        return;
    };
    let pixels = painter.pixels_per_point();
    let unit = (unit * pixels).round().max(1.0) / pixels;
    let size = Vec2::new((max.0 + 1 - min.0) as f32, (max.1 + 1 - min.1) as f32) * unit;
    let corner = ((centre - size / 2.0).to_vec2() * pixels).round() / pixels;
    let corner = Pos2::new(corner.x, corner.y) - Vec2::new(min.0 as f32, min.1 as f32) * unit;
    let mut mesh = Mesh::default();
    for (y, row) in rows.iter().enumerate() {
        for (start, length) in runs(row) {
            let at = corner + Vec2::new(start as f32, y as f32) * unit;
            let size = Vec2::new(length as f32, 1.0) * unit;
            mesh.add_colored_rect(Rect::from_min_size(at, size), color);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// How large the blocks of `rows` are drawn by [`centred`] at `unit`
/// points a block, without the empty room of their grid: to place them by
/// an edge.
pub fn ink_size(rows: &[&str], unit: f32) -> Vec2 {
    ink(rows).map_or(Vec2::ZERO, |(min, max)| {
        Vec2::new((max.0 + 1 - min.0) as f32, (max.1 + 1 - min.1) as f32) * unit
    })
}

/// Paints `rows` as [`centred`] does, with the left edge of its blocks at
/// `left.x`, centred on `left.y`.
pub fn from_left(painter: &Painter, rows: &[&str], left: Pos2, unit: f32, color: Color32) {
    let half = ink_size(rows, unit).x / 2.0;
    centred(painter, rows, left + Vec2::new(half, 0.0), unit, color);
}

/// Paints `rows` as [`centred`] does, with the right edge of its blocks at
/// `right.x`, centred on `right.y`.
pub fn from_right(painter: &Painter, rows: &[&str], right: Pos2, unit: f32, color: Color32) {
    let half = ink_size(rows, unit).x / 2.0;
    centred(painter, rows, right - Vec2::new(half, 0.0), unit, color);
}

/// The first and last column and row that hold a block, if any does.
fn ink(rows: &[&str]) -> Option<((usize, usize), (usize, usize))> {
    let mut bounds: Option<((usize, usize), (usize, usize))> = None;
    for (y, row) in rows.iter().enumerate() {
        for (start, length) in runs(row) {
            let (first, last) = (start, start + length - 1);
            bounds = Some(match bounds {
                None => ((first, y), (last, y)),
                Some((min, max)) => ((min.0.min(first), min.1), (max.0.max(last), y)),
            });
        }
    }
    bounds
}

/// The runs of blocks ('#') in a row: where each starts and its length.
fn runs(row: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut start = None;
    for (x, c) in row.chars().chain(std::iter::once('.')).enumerate() {
        match (c == '#', start) {
            (true, None) => start = Some(x),
            (false, Some(s)) => {
                found.push((s, x - s));
                start = None;
            }
            _ => {}
        }
    }
    found
}

/// A quiet field of blocks over `rect`: small blocks of a coarse grid light
/// up and fade, each on its own slow beat, faster while `busy`, like distant
/// pixels.
pub fn field(painter: &Painter, rect: Rect, time: f64, busy: bool) {
    let cell = 36.0;
    let block = 6.0;
    let columns = (rect.width() / cell) as u32 + 1;
    let rows = (rect.height() / cell) as u32 + 1;
    let speed = if busy { 1.4 } else { 0.4 };
    for row in 0..rows {
        for column in 0..columns {
            let seed = hash(column, row);
            // Most blocks stay dark: the field is behind, not beside, what
            // the screen says.
            if seed % 8 != 0 {
                continue;
            }
            let phase = f64::from(seed % 1000) / 1000.0 * std::f64::consts::TAU;
            let glow = ((time * speed + phase).sin() * 0.5 + 0.5).powi(4) as f32;
            if glow < 0.03 {
                continue;
            }
            let shade = (glow * 48.0) as u8;
            let min = rect.min + Vec2::new(column as f32, row as f32) * cell;
            painter.rect_filled(
                Rect::from_min_size(min, Vec2::splat(block)),
                0.0,
                Color32::from_gray(shade),
            );
        }
    }
}

/// A small spinner of four blocks chasing round a square, for waiting.
pub fn spinner(painter: &Painter, center: Pos2, size: f32, time: f64) {
    let unit = size / 3.0;
    let ring = [
        (0, 0),
        (1, 0),
        (2, 0),
        (2, 1),
        (2, 2),
        (1, 2),
        (0, 2),
        (0, 1),
    ];
    let head = (time * 10.0) as usize % ring.len();
    for (i, (x, y)) in ring.iter().enumerate() {
        let age = (head + ring.len() - i) % ring.len();
        if age > 3 {
            continue;
        }
        let shade = 245 - age as u8 * 55;
        let min = center - Vec2::splat(size / 2.0) + Vec2::new(*x as f32, *y as f32) * unit;
        painter.rect_filled(
            Rect::from_min_size(min, Vec2::splat(unit * 0.8)),
            0.0,
            Color32::from_gray(shade),
        );
    }
}

/// Repaint interval for the background field animation: paused completely when
/// hidden or unfocused (0% CPU/GPU while sharing in the background), 15 fps
/// when focused during active sharing, and 30 fps when focused and idle.
pub fn repaint_interval(hidden: bool, focused: bool, busy: bool) -> Option<std::time::Duration> {
    if hidden || !focused {
        None
    } else if busy {
        Some(std::time::Duration::from_millis(66))
    } else {
        Some(std::time::Duration::from_millis(33))
    }
}

/// Schedules the next background animation repaint when the window is focused.
pub fn animate(ctx: &egui::Context, hidden: bool, focused: bool, busy: bool) {
    if let Some(delay) = repaint_interval(hidden, focused, busy) {
        ctx.request_repaint_after(delay);
    }
}

/// A number that looks random for each cell, the same every time.
pub fn hash(x: u32, y: u32) -> u32 {
    let mut h = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_cover_every_block_once() {
        assert_eq!(runs("..##.#..###"), vec![(2, 2), (5, 1), (8, 3)]);
        assert!(runs("....").is_empty());
        for icon in [&super::super::icons::SHARE, &super::super::icons::CUP] {
            for row in icon.iter() {
                assert_eq!(row.len(), 24);
                let blocks: usize = runs(row).iter().map(|r| r.1).sum();
                assert_eq!(blocks, row.matches('#').count());
            }
        }
    }

    #[test]
    fn the_ink_is_bounded_by_its_blocks() {
        assert_eq!(
            ink(&["....", ".#..", "..##", "...."]),
            Some(((1, 1), (3, 2)))
        );
        assert_eq!(ink(&["...", "..."]), None);
    }

    #[test]
    fn repaint_interval_stops_when_hidden_or_unfocused_and_calms_while_busy() {
        assert_eq!(repaint_interval(true, false, false), None);
        assert_eq!(repaint_interval(true, true, false), None);
        assert_eq!(repaint_interval(false, false, false), None);
        assert_eq!(repaint_interval(false, false, true), None);
        assert_eq!(
            repaint_interval(false, true, false),
            Some(std::time::Duration::from_millis(33))
        );
        assert_eq!(
            repaint_interval(false, true, true),
            Some(std::time::Duration::from_millis(66))
        );
    }
}
