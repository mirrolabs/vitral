// SPDX-License-Identifier: AGPL-3.0-only
//! The tiles a video drawn straight on a 2D canvas shows in, kept out of the
//! exact pixels drawn there. On a 2D canvas a video's picture is painted
//! into the canvas once, so exact pixels drawn over its tiles afterwards,
//! which below a video are older than it, replaced it: a square of an older
//! picture travelled with the cursor, and bands of it showed while
//! something moved. (With WebGL the videos are drawn again over the
//! picture at every present, and this is not needed.)

use vitral_proto::Rect;

/// Where a video drawn straight shows: the tile side, the columns and rows
/// of tiles, and one bit for each, row by row, the least significant bit of
/// each byte first. A tile side of 0 means the whole layer.
pub type Shown<'a> = (u32, u32, u32, &'a [u8]);

/// True if tile `index` is set in `bits`.
fn set(bits: &[u8], index: u32) -> bool {
    bits.get(index as usize / 8)
        .is_some_and(|b| b & (1 << (index % 8)) != 0)
}

/// The parts of `r` that a video at `area`, shown in `shown`, leaves
/// uncovered.
pub fn outside(r: Rect, area: Rect, shown: Shown<'_>) -> Vec<Rect> {
    let (tile, columns, rows, bits) = shown;
    if tile == 0 {
        return crate::convert::outside(r, area);
    }
    let Some(inside) = intersection(r, area) else {
        return vec![r];
    };
    let mut parts = crate::convert::outside(r, inside);
    let rows_of = |from: u32, to: u32| (from - area.y) / tile..(to - area.y).div_ceil(tile);
    let columns_of = |from: u32, to: u32| (from - area.x) / tile..(to - area.x).div_ceil(tile);
    for row in rows_of(inside.y, inside.y + inside.h).take_while(|&row| row < rows) {
        let top = (area.y + row * tile).max(inside.y);
        let bottom = (area.y + (row + 1) * tile).min(inside.y + inside.h);
        let mut run: Option<u32> = None;
        let span = columns_of(inside.x, inside.x + inside.w);
        let last = span.end.min(columns);
        for column in span.start..=last {
            let free = column < last && !set(bits, row * columns + column);
            match (free, run) {
                (true, None) => run = Some(column),
                (false, Some(first)) => {
                    let left = (area.x + first * tile).max(inside.x);
                    let right = (area.x + column * tile).min(inside.x + inside.w);
                    parts.push(Rect::new(left, top, right - left, bottom - top));
                    run = None;
                }
                _ => {}
            }
        }
    }
    parts.retain(|p| !p.is_empty());
    parts
}

/// The tiles of a video at `area` that `was` showed and `now` does not, as
/// areas of the output: they are to be drawn exact again.
pub fn uncovered(area: Rect, was: Shown<'_>, now: Shown<'_>) -> Vec<Rect> {
    let (tile, columns, rows, bits) = was;
    if tile == 0 {
        return outside_of(area, now);
    }
    let shows_now = |x: u32, y: u32| shows(area, now, x, y);
    (0..rows)
        .flat_map(|row| (0..columns).map(move |column| (row, column)))
        .filter(|&(row, column)| set(bits, row * columns + column))
        .map(|(row, column)| {
            let (x, y) = (area.x + column * tile, area.y + row * tile);
            let (w, h) = (tile.min(area.x + area.w - x), tile.min(area.y + area.h - y));
            Rect::new(x, y, w, h)
        })
        .filter(|t| !shows_now(t.x, t.y))
        .collect()
}

/// The parts of `area` that `now` does not show.
fn outside_of(area: Rect, now: Shown<'_>) -> Vec<Rect> {
    outside(area, area, now)
}

/// True if `now` shows the video at `area` at pixel (`x`, `y`) of the output.
fn shows(area: Rect, now: Shown<'_>, x: u32, y: u32) -> bool {
    let (tile, columns, _, bits) = now;
    if tile == 0 {
        return true;
    }
    let (column, row) = ((x - area.x) / tile, (y - area.y) / tile);
    column < columns && set(bits, row * columns + column)
}

fn intersection(a: Rect, b: Rect) -> Option<Rect> {
    let (x0, y0) = (a.x.max(b.x), a.y.max(b.y));
    let (x1, y1) = ((a.x + a.w).min(b.x + b.w), (a.y + a.h).min(b.y + b.h));
    (x0 < x1 && y0 < y1).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(parts: &[Rect]) -> u32 {
        parts.iter().map(|p| p.w * p.h).sum()
    }

    #[test]
    fn exact_pixels_keep_out_of_the_tiles_a_video_shows_in() {
        // A video at 100,50 of 96 by 64: 3 by 2 tiles of 32, of which the
        // first row's middle tile and the second row's last show.
        let video = Rect::new(100, 50, 96, 64);
        let bits = [0b10_0010];
        let shown = (32, 3, 2, &bits[..]);
        // A cursor's square over the middle tile only: nothing is drawn.
        assert!(outside(Rect::new(135, 55, 20, 20), video, shown).is_empty());
        // Over the first tile, which the video does not show: all of it.
        assert_eq!(
            outside(Rect::new(102, 52, 20, 20), video, shown),
            vec![Rect::new(102, 52, 20, 20)]
        );
        // The whole screen: all but the two tiles.
        let screen = Rect::new(0, 0, 400, 300);
        let parts = outside(screen, video, shown);
        assert_eq!(area(&parts), 400 * 300 - 2 * 32 * 32);
        for p in &parts {
            assert!(intersection(*p, Rect::new(132, 50, 32, 32)).is_none());
            assert!(intersection(*p, Rect::new(164, 82, 32, 32)).is_none());
        }
        // A video shown whole: nothing inside it.
        let whole = outside(screen, video, (0, 0, 0, &[]));
        assert_eq!(area(&whole), 400 * 300 - 96 * 64);
    }

    #[test]
    fn a_layer_whose_size_is_no_multiple_of_the_tile_keeps_its_edge_tiles_out() {
        // 70 by 40: 3 by 2 tiles, the last column 6 wide, the last row 8.
        let video = Rect::new(0, 0, 70, 40);
        let bits = [0b10_0000];
        let parts = outside(video, video, (32, 3, 2, &bits[..]));
        assert_eq!(area(&parts), 70 * 40 - 6 * 8);
    }

    #[test]
    fn tiles_a_video_stops_showing_in_are_drawn_again() {
        let video = Rect::new(10, 20, 96, 64);
        let (was, now) = ([0b11_0011], [0b01_0001]);
        let gone = uncovered(video, (32, 3, 2, &was[..]), (32, 3, 2, &now[..]));
        assert_eq!(
            gone,
            vec![Rect::new(42, 20, 32, 32), Rect::new(74, 52, 32, 32)]
        );
        // From the whole layer to a mask: all but its tiles.
        let gone = uncovered(video, (0, 0, 0, &[]), (32, 3, 2, &now[..]));
        assert_eq!(area(&gone), 96 * 64 - 2 * 32 * 32);
    }
}
