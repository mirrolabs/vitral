// SPDX-License-Identifier: AGPL-3.0-only
//! The cursor as a device shows it: larger or smaller than the computer's
//! own, as the user chose for that device in the application (`cursor
//! DEVICE PERCENT`, [`crate::command`]); the computer's own cursor stays as
//! it is. Resized smoothly, with its hot spot where it points. A picture
//! finer than the monitor goes as it is to a device that takes it, and
//! averaged down to the monitor's pixels to one that does not.

use std::collections::HashMap;
use std::sync::Mutex;

use vitral_engine::Engine;

use super::latest::CursorImage;

/// How large each device shows the cursor, in percent, by device: chosen
/// once for the device in the application, whichever screen shows it.
static SIZES: Mutex<Option<HashMap<String, u32>>> = Mutex::new(None);

/// Has `device` show the cursor at `percent` of its size, from its next
/// picture; the screen that shows it sends it again when it next wakes.
pub fn set_cursor_size(device: &str, percent: u32) {
    let mut sizes = crate::lock(&SIZES);
    sizes
        .get_or_insert_with(HashMap::new)
        .insert(device.to_owned(), percent);
}

/// How large `device` shows the cursor, in percent of its size.
pub(super) fn cursor_size(device: &str) -> u32 {
    SIZES
        .lock()
        .ok()
        .and_then(|sizes| sizes.as_ref()?.get(device).copied())
        .unwrap_or(100)
}

/// The largest cursor picture sent, in pixels a side: what the protocol
/// and the browsers' own cursors take.
const LARGEST: u32 = 256;

/// The cursor as one device shows it: its size, in percent of the
/// computer's, and a small cache of trimmed pictures for recent cursor shapes
/// (arrow, hand, I-beam) so hovering over video controls avoids repeated scans.
pub(super) struct DeviceCursor {
    size: u32,
    /// Whether the device takes pictures finer than the monitor.
    fine: bool,
    trimmed: Vec<(CursorImage, u32, CursorImage)>,
}

/// Recent cursor shapes cached per device before evicting the oldest entry.
const CURSOR_CACHE: usize = 8;

impl Default for DeviceCursor {
    fn default() -> Self {
        Self {
            size: 100,
            fine: false,
            trimmed: Vec::new(),
        }
    }
}

impl DeviceCursor {
    /// Takes `size`; true if it changed, and the picture must go again.
    pub(super) fn set_size(&mut self, size: u32) -> bool {
        std::mem::replace(&mut self.size, size) != size
    }

    /// The cursor of a device that takes pictures finer than the monitor,
    /// or not ([`Engine::takes_fine_cursor`]).
    pub(super) fn new(fine: bool) -> Self {
        Self {
            fine,
            ..Self::default()
        }
    }

    /// Has `engine` send the computer's cursor `image` as the device shows
    /// it, with transparent margins trimmed so cursor shape changes do not
    /// flood the link with empty pixels.
    pub(super) fn send(&mut self, image: &CursorImage, engine: &mut Engine) -> crate::Result<()> {
        let i = self.wire_picture(image);
        let (size, hot) = ((i.width, i.height), (i.hot_x, i.hot_y));
        engine.set_fine_cursor_image(i.density.max(1), size, hot, &i.pixels)?;
        Ok(())
    }

    /// The resized/coarsened picture with fully transparent outer margins
    /// trimmed, cached across recent shapes for this device size.
    fn wire_picture<'a>(&'a mut self, image: &'a CursorImage) -> &'a CursorImage {
        let size = self.size;
        if let Some(pos) = self
            .trimmed
            .iter()
            .position(|(from, s, _)| *s == size && from == image)
        {
            return &self.trimmed[pos].2;
        }
        let scaled = self.picture(image);
        let trimmed = trim_transparent(&scaled);
        if self.trimmed.len() >= CURSOR_CACHE {
            self.trimmed.remove(0);
        }
        self.trimmed.push((image.clone(), size, trimmed));
        &self.trimmed.last().unwrap().2
    }

    /// The computer's cursor `image` as the device shows it.
    pub(super) fn picture(&mut self, image: &CursorImage) -> CursorImage {
        let as_it_is = self.fine || image.density <= 1;
        if as_it_is && self.size == 100 {
            return image.clone();
        }
        if as_it_is {
            resized(image, self.size)
        } else {
            resized(&coarse(image), self.size)
        }
    }
}

/// Crops fully transparent (`alpha == 0`) outer margins from `image` while
/// keeping `(hot_x, hot_y)` inside bounds and aligning the top-left crop
/// origin down to a multiple of `density` so hotspot placement remains
/// bit-exact on every receiver.
pub(super) fn trim_transparent(image: &CursorImage) -> CursorImage {
    let (w, h) = (usize::from(image.width), usize::from(image.height));
    if w == 0 || h == 0 || image.pixels.len() != w * h {
        return image.clone();
    }
    let hot_x = usize::from(image.hot_x).min(w - 1);
    let hot_y = usize::from(image.hot_y).min(h - 1);
    let (mut min_x, mut max_x) = (hot_x, hot_x);
    let (mut min_y, mut max_y) = (hot_y, hot_y);
    for y in 0..h {
        let row = &image.pixels[y * w..(y + 1) * w];
        for (x, &p) in row.iter().enumerate() {
            if (p >> 24) != 0 {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    let d = usize::from(image.density.max(1));
    let x0 = min_x - (min_x % d);
    let y0 = min_y - (min_y % d);
    let new_w = max_x - x0 + 1;
    let new_h = max_y - y0 + 1;
    if x0 == 0 && y0 == 0 && new_w == w && new_h == h {
        return image.clone();
    }
    let mut pixels = Vec::with_capacity(new_w * new_h);
    for y in y0..=max_y {
        let start = y * w + x0;
        pixels.extend_from_slice(&image.pixels[start..start + new_w]);
    }
    CursorImage {
        width: new_w as u16,
        height: new_h as u16,
        hot_x: (hot_x - x0) as u16,
        hot_y: (hot_y - y0) as u16,
        pixels,
        density: image.density,
    }
}

/// `image` at `percent` of its size; the same picture at 100.
pub(crate) fn resized(image: &CursorImage, percent: u32) -> CursorImage {
    if percent == 100 || image.width == 0 || image.height == 0 {
        return image.clone();
    }
    let (w, h) = (u32::from(image.width), u32::from(image.height));
    let size = |v: u32| (v * percent / 100).clamp(1, LARGEST);
    let (nw, nh) = (size(w), size(h));
    let mut pixels = Vec::with_capacity((nw * nh) as usize);
    for y in 0..nh {
        for x in 0..nw {
            // The point of the source this pixel's centre falls on.
            let sx = ((x as f32 + 0.5) * w as f32 / nw as f32 - 0.5).max(0.0);
            let sy = ((y as f32 + 0.5) * h as f32 / nh as f32 - 0.5).max(0.0);
            pixels.push(sample(image, sx, sy));
        }
    }
    let hot = |v: u16, of: u32| ((u32::from(v) * percent / 100).min(of - 1)) as u16;
    CursorImage {
        width: nw as u16,
        height: nh as u16,
        hot_x: hot(image.hot_x, nw),
        hot_y: hot(image.hot_y, nh),
        pixels,
        density: image.density,
    }
}

/// `image`, finer than the monitor, at the monitor's own pixels: each the
/// average of the fine ones it covers, weighted by their alpha.
fn coarse(image: &CursorImage) -> CursorImage {
    let d = u32::from(image.density.max(1));
    let (w, h) = (u32::from(image.width), u32::from(image.height));
    let (cw, ch) = (w.div_ceil(d), h.div_ceil(d));
    let mut pixels = Vec::with_capacity((cw * ch) as usize);
    for y in 0..ch {
        for x in 0..cw {
            let mut sum = [0u64; 4];
            let mut count = 0;
            for sy in y * d..((y + 1) * d).min(h) {
                for sx in x * d..((x + 1) * d).min(w) {
                    let p = image.pixels[(sy * w + sx) as usize];
                    let alpha = u64::from(p >> 24);
                    sum[0] += alpha;
                    for (i, shift) in [(1, 16), (2, 8), (3, 0)] {
                        sum[i] += u64::from((p >> shift) & 0xFF) * alpha;
                    }
                    count += 1;
                }
            }
            pixels.push(if sum[0] == 0 {
                0
            } else {
                let c = |v: u64| ((v + sum[0] / 2) / sum[0]).min(255) as u32;
                let a = ((sum[0] + count / 2) / count).min(255) as u32;
                (a << 24) | (c(sum[1]) << 16) | (c(sum[2]) << 8) | c(sum[3])
            });
        }
    }
    let hot = |v: u16, of: u32| ((u32::from(v) / d).min(of - 1)) as u16;
    CursorImage {
        width: cw as u16,
        height: ch as u16,
        hot_x: hot(image.hot_x, cw),
        hot_y: hot(image.hot_y, ch),
        pixels,
        density: 1,
    }
}

/// The source at (`x`, `y`), between its four nearest pixels, averaged with
/// their alpha so that transparent pixels do not darken the edges.
fn sample(image: &CursorImage, x: f32, y: f32) -> u32 {
    let (w, h) = (usize::from(image.width), usize::from(image.height));
    let (x0, y0) = ((x as usize).min(w - 1), (y as usize).min(h - 1));
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let mut sum = [0.0f32; 4];
    for (px, py, weight) in [
        (x0, y0, (1.0 - fx) * (1.0 - fy)),
        (x1, y0, fx * (1.0 - fy)),
        (x0, y1, (1.0 - fx) * fy),
        (x1, y1, fx * fy),
    ] {
        let p = image.pixels[py * w + px];
        let alpha = ((p >> 24) & 0xFF) as f32 * weight;
        sum[0] += alpha;
        for (i, shift) in [(1, 16), (2, 8), (3, 0)] {
            sum[i] += ((p >> shift) & 0xFF) as f32 * alpha;
        }
    }
    if sum[0] <= 0.0 {
        return 0;
    }
    let channel = |v: f32| (v / sum[0]).round().clamp(0.0, 255.0) as u32;
    let alpha = sum[0].round().clamp(0.0, 255.0) as u32;
    (alpha << 24) | (channel(sum[1]) << 16) | (channel(sum[2]) << 8) | channel(sum[3])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 4 by 4 white cursor on transparent, its hot spot at (1, 1).
    fn cursor() -> CursorImage {
        let pixels = (0..16)
            .map(|i| if i % 4 < 2 { 0xFFFF_FFFF } else { 0 })
            .collect();
        CursorImage {
            width: 4,
            height: 4,
            hot_x: 1,
            hot_y: 1,
            pixels,
            density: 1,
        }
    }

    #[test]
    fn a_cursor_grows_with_its_hot_spot_and_keeps_its_colours() {
        let big = resized(&cursor(), 200);
        assert_eq!((big.width, big.height), (8, 8));
        assert_eq!((big.hot_x, big.hot_y), (2, 2));
        // Inside the white part: white, opaque; far outside: transparent.
        assert_eq!(big.pixels[0], 0xFFFF_FFFF);
        assert_eq!(big.pixels[7] >> 24, 0);
        // The edge fades, without turning grey.
        let edge = big.pixels[4];
        assert!(edge >> 24 > 0 && edge >> 24 < 255, "{edge:08x}");
        assert_eq!(edge & 0xFF_FFFF, 0xFF_FFFF);
    }

    #[test]
    fn a_device_resizes_each_picture_once_for_its_size() {
        let mut device = DeviceCursor::default();
        assert!(!device.set_size(100));
        assert!(device.picture(&cursor()) == cursor());
        assert!(device.set_size(200));
        assert_eq!(device.picture(&cursor()).width, 8);
        assert!(!device.set_size(200));
    }

    #[test]
    fn a_cursor_at_its_own_size_is_the_same_and_a_huge_one_is_bounded() {
        assert!(resized(&cursor(), 100) == cursor());
        let huge = resized(&cursor(), 40_000);
        assert_eq!((huge.width, huge.height), (256, 256));
        let small = resized(&cursor(), 50);
        assert_eq!((small.width, small.height, small.hot_x), (2, 2, 0));
    }

    #[test]
    fn a_fine_cursor_goes_as_it_is_or_averaged_down() {
        let fine = CursorImage {
            density: 2,
            hot_x: 3,
            hot_y: 2,
            ..cursor()
        };
        let mut device = DeviceCursor::new(true);
        assert!(device.picture(&fine) == fine);
        let mut device = DeviceCursor::new(false);
        let coarse = device.picture(&fine);
        assert_eq!((coarse.width, coarse.height, coarse.density), (2, 2, 1));
        assert_eq!((coarse.hot_x, coarse.hot_y), (1, 1));
        assert_eq!(coarse.pixels, [0xFFFF_FFFF, 0, 0xFFFF_FFFF, 0]);
        // Larger for the device: from the fine pixels, still fine.
        let mut device = DeviceCursor::new(true);
        device.set_size(200);
        let big = device.picture(&fine);
        assert_eq!((big.width, big.density), (8, 2));
    }

    #[test]
    fn transparent_margins_are_trimmed_with_density_aligned_hotspot() {
        // A 128x128 fine cursor (density 4) whose visible I-beam sits in
        // columns 58..68, rows 35..95 with hotspot at (63, 65).
        let (w, h) = (128usize, 128usize);
        let mut pixels = vec![0u32; w * h];
        for y in 35..=95 {
            for x in 58..=68 {
                pixels[y * w + x] = 0xFF00_0000;
            }
        }
        let full = CursorImage {
            width: w as u16,
            height: h as u16,
            hot_x: 63,
            hot_y: 65,
            pixels,
            density: 4,
        };
        let trimmed = trim_transparent(&full);
        // x0 = 58 - (58 % 4) = 56, max_x = 68 -> width = 13
        // y0 = 35 - (35 % 4) = 32, max_y = 95 -> height = 64
        assert_eq!((trimmed.width, trimmed.height), (13, 64));
        assert_eq!((trimmed.hot_x, trimmed.hot_y), (63 - 56, 65 - 32));
        assert_eq!(trimmed.density, 4);
        assert!(
            trimmed.pixels.len() * 10 < full.pixels.len(),
            "expected >10x reduction: {} vs {}",
            trimmed.pixels.len(),
            full.pixels.len()
        );
        // Every visible pixel matches its exact relative position from hotspot.
        let rel_x = (trimmed.hot_x as i32) - (full.hot_x as i32);
        let rel_y = (trimmed.hot_y as i32) - (full.hot_y as i32);
        assert_eq!((rel_x, rel_y), (-56, -32));
        assert_eq!(trimmed.pixels[(35 - 32) * 13 + (58 - 56)], 0xFF00_0000);
        assert_eq!(trimmed.pixels[(95 - 32) * 13 + (68 - 56)], 0xFF00_0000);
        assert_eq!(trimmed.pixels[0], 0);
    }

    #[test]
    fn transparent_trim_keeps_hotspot_in_bounds_even_when_empty() {
        let empty = CursorImage {
            width: 64,
            height: 64,
            hot_x: 10,
            hot_y: 15,
            pixels: vec![0; 64 * 64],
            density: 1,
        };
        let trimmed = trim_transparent(&empty);
        assert_eq!((trimmed.width, trimmed.height), (1, 1));
        assert_eq!((trimmed.hot_x, trimmed.hot_y), (0, 0));
        assert_eq!(trimmed.pixels, vec![0]);

        // Visible pixel away from hotspot: both remain inside cropped bounds.
        let mut pixels = vec![0u32; 32 * 32];
        pixels[20 * 32 + 25] = 0xFFFF_FFFF;
        let offset = CursorImage {
            width: 32,
            height: 32,
            hot_x: 4,
            hot_y: 6,
            pixels,
            density: 2,
        };
        let trimmed = trim_transparent(&offset);
        assert_eq!((trimmed.width, trimmed.height), (22, 15));
        assert_eq!((trimmed.hot_x, trimmed.hot_y), (0, 0));
        assert_eq!(trimmed.pixels[14 * 22 + 21], 0xFFFF_FFFF);
    }
}
