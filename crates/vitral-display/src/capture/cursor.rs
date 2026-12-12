// SPDX-License-Identifier: AGPL-3.0-only
//! The cursor, which PipeWire sends as metadata apart from the picture.

use pipewire::spa::buffer::meta::MetaCursor;
use pipewire::spa::param::video::VideoFormat;

use vitral_sender::screen::{CursorImage, Pointer};

/// An arrow, 12 by 19: '#' black outline, '.' white, ' ' clear. Used as a
/// fallback bitmap on GNOME 46–48 virtual monitors until Mutter sends the
/// first cursor shape update on `cursor-changed`.
const ARROW: [&str; 19] = [
    "#           ",
    "##          ",
    "#.#         ",
    "#..#        ",
    "#...#       ",
    "#....#      ",
    "#.....#     ",
    "#......#    ",
    "#.......#   ",
    "#........#  ",
    "#.........# ",
    "#......#####",
    "#...#..#    ",
    "#..# #..#   ",
    "#.#  #..#   ",
    "##    #..#  ",
    "#     #..#  ",
    "       ##   ",
    "            ",
];

/// Fallback arrow cursor picture, ARGB8888 with straight alpha, hot spot at tip.
pub fn arrow() -> CursorImage {
    let pixels = ARROW
        .iter()
        .flat_map(|row| row.chars())
        .map(|c| match c {
            '#' => 0xff00_0000,
            '.' => 0xffff_ffff,
            _ => 0,
        })
        .collect();
    CursorImage {
        width: 12,
        height: 19,
        hot_x: 0,
        hot_y: 0,
        pixels,
        density: 1,
    }
}

/// The cursor of a buffer's metadata: its position, and its picture when
/// GNOME sends a new one.
pub(super) fn read_cursor(meta: &MetaCursor) -> Pointer {
    if meta.id() == 0 {
        return Pointer::default();
    }
    let position = meta.position();
    let image = meta.bitmap().and_then(|bitmap| {
        let size = bitmap.size();
        let (w, h) = (size.width, size.height);
        if w == 0 || h == 0 || w > 256 || h > 256 {
            return None;
        }
        let data = bitmap.bitmap_data()?;
        let stride = bitmap.stride().unsigned_abs() as usize;
        let hot = meta.hotspot();
        let order = match bitmap.format() {
            VideoFormat::RGBA => [0, 1, 2, 3],
            VideoFormat::BGRA => [2, 1, 0, 3],
            VideoFormat::ARGB => [1, 2, 3, 0],
            VideoFormat::ABGR => [3, 2, 1, 0],
            _ => return None,
        };
        let mut pixels = Vec::with_capacity((w * h) as usize);
        for y in 0..h as usize {
            let line = data.get(y * stride..y * stride + w as usize * 4)?;
            pixels.extend(line.chunks_exact(4).map(|p| {
                let (r, g, b, a) = (p[order[0]], p[order[1]], p[order[2]], p[order[3]]);
                u32::from_be_bytes([a, r, g, b])
            }));
        }
        Some(CursorImage {
            width: w as u16,
            height: h as u16,
            hot_x: hot.x.clamp(0, w as i32 - 1) as u16,
            hot_y: hot.y.clamp(0, h as i32 - 1) as u16,
            pixels,
            density: 1,
        })
    });
    Pointer {
        x: position.x,
        y: position.y,
        visible: true,
        image,
        caret: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_arrow_has_matching_dimensions_and_opaque_tip() {
        let img = arrow();
        assert_eq!(img.width, 12);
        assert_eq!(img.height, 19);
        assert_eq!((img.hot_x, img.hot_y), (0, 0));
        assert_eq!(
            img.pixels.len(),
            usize::from(img.width) * usize::from(img.height)
        );
        assert_eq!(img.pixels[0], 0xff00_0000);
    }
}
