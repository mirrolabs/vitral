// SPDX-License-Identifier: AGPL-3.0-only
//! A cursor's picture from the bitmaps Windows keeps for it, as 32-bit
//! pixels read top row first: a color bitmap, with or without alpha, and a
//! mask; or, for a monochrome cursor, a mask twice as tall whose top half is
//! the AND mask and bottom half the XOR mask.

/// A cursor picture: ARGB with straight alpha, rows top first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub hot_x: u32,
    pub hot_y: u32,
    pub pixels: Vec<u32>,
}

const BLACK: u32 = 0xff00_0000;
const WHITE: u32 = 0xffff_ffff;

/// Bytes of one 32-bit pixel, blue first.
fn bgra(bytes: &[u8], i: usize) -> Option<[u8; 4]> {
    bytes.get(i * 4..i * 4 + 4)?.try_into().ok()
}

/// A set bit of a mask read as 32-bit pixels: anything but black.
fn set(mask: &[u8], i: usize) -> bool {
    bgra(mask, i).is_some_and(|p| p[..3] != [0, 0, 0])
}

/// A color cursor: its own alpha where it has one, else opaque where the
/// mask is clear.
pub fn color(width: u32, height: u32, color: &[u8], mask: &[u8]) -> Option<Vec<u32>> {
    let count = width as usize * height as usize;
    if color.len() < count * 4 {
        return None;
    }
    let has_alpha = (0..count).any(|i| bgra(color, i).is_some_and(|p| p[3] != 0));
    (0..count)
        .map(|i| {
            let [b, g, r, a] = bgra(color, i)?;
            let a = if has_alpha {
                a
            } else if set(mask, i) {
                0
            } else {
                0xff
            };
            Some(u32::from_be_bytes([a, r, g, b]))
        })
        .collect()
}

/// A monochrome cursor, from its mask `width` by `2 * height`: black or
/// white where the AND mask is clear, clear where only the AND mask is set,
/// and where both are set, which inverts the screen, black with a white
/// edge, to be seen on any background.
pub fn monochrome(width: u32, height: u32, mask: &[u8]) -> Option<Vec<u32>> {
    let count = width as usize * height as usize;
    if mask.len() < count * 8 {
        return None;
    }
    let (and, xor) = mask.split_at(count * 4);
    let mut pixels: Vec<u32> = (0..count)
        .map(|i| match (set(and, i), set(xor, i)) {
            (false, false) => BLACK,
            (false, true) => WHITE,
            (true, false) => 0,
            (true, true) => BLACK,
        })
        .collect();
    let inverts: Vec<bool> = (0..count).map(|i| set(and, i) && set(xor, i)).collect();
    let (w, h) = (width as usize, height as usize);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let beside = [
                (x > 0).then(|| i - 1),
                (x + 1 < w).then(|| i + 1),
                (y > 0).then(|| i - w),
                (y + 1 < h).then(|| i + w),
            ];
            if pixels[i] == 0 && beside.into_iter().flatten().any(|j| inverts[j]) {
                pixels[i] = WHITE;
            }
        }
    }
    Some(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(b: u8, g: u8, r: u8, a: u8) -> [u8; 4] {
        [b, g, r, a]
    }

    #[test]
    fn a_color_cursor_with_alpha_keeps_it() {
        let bitmap: Vec<u8> = [px(1, 2, 3, 0x80), px(0, 0, 0, 0)].concat();
        let mask = vec![0; 8];
        assert_eq!(color(2, 1, &bitmap, &mask), Some(vec![0x8003_0201, 0]));
    }

    #[test]
    fn a_color_cursor_without_alpha_takes_the_mask() {
        let bitmap: Vec<u8> = [px(1, 2, 3, 0), px(9, 9, 9, 0)].concat();
        let mask: Vec<u8> = [px(0, 0, 0, 0), px(255, 255, 255, 0)].concat();
        assert_eq!(
            color(2, 1, &bitmap, &mask),
            Some(vec![0xff03_0201, 0x0009_0909])
        );
    }

    #[test]
    fn a_monochrome_cursor_shows_on_any_background() {
        // One row of three: transparent, inverting, black; then white.
        let on = px(255, 255, 255, 0);
        let off = px(0, 0, 0, 0);
        let and = [on, on, off];
        let xor = [off, on, off];
        let mask: Vec<u8> = [and, xor].concat().concat();
        assert_eq!(monochrome(3, 1, &mask), Some(vec![WHITE, BLACK, BLACK]));
    }

    #[test]
    fn short_bitmaps_give_nothing() {
        assert_eq!(color(2, 2, &[0; 8], &[]), None);
        assert_eq!(monochrome(2, 2, &[0; 16]), None);
    }
}
