// SPDX-License-Identifier: AGPL-3.0-only
//! Drawing for the synthetic interface pictures: a seeded random source, a
//! picture of XRGB8888 pixels, flat and graded areas, anti-aliased discs and
//! text with grey or subpixel anti-aliasing.

use std::path::Path;

use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};

/// A small seeded random source (SplitMix64): the same seed, the same
/// pictures, on every computer.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in `lo..=hi`.
    pub fn range(&mut self, lo: u32, hi: u32) -> u32 {
        lo + (self.next_u64() % u64::from(hi - lo + 1)) as u32
    }

    /// True `percent` times in a hundred.
    pub fn chance(&mut self, percent: u32) -> bool {
        self.range(0, 99) < percent
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.range(0, items.len() as u32 - 1) as usize]
    }
}

/// An opaque XRGB8888 colour from its channels.
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    0xFF00_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

fn channels(c: u32) -> [f32; 3] {
    [(c >> 16) & 0xFF, (c >> 8) & 0xFF, c & 0xFF].map(|v| v as f32)
}

/// `c` moved towards `towards` by `t` (0 to 1).
pub fn mix(c: u32, towards: u32, t: f32) -> u32 {
    let (a, b) = (channels(c), channels(towards));
    let m = |i: usize| (a[i] + (b[i] - a[i]) * t).round().clamp(0.0, 255.0) as u8;
    rgb(m(0), m(1), m(2))
}

/// The three faces the application bundles, under the OFL.
pub struct Fonts {
    pub sans: FontVec,
    pub medium: FontVec,
    pub mono: FontVec,
}

impl Fonts {
    /// Reads Geist Regular, Geist Medium and Geist Mono from `dir`.
    pub fn load(dir: &Path) -> std::io::Result<Self> {
        let read = |name: &str| -> std::io::Result<FontVec> {
            let bytes = std::fs::read(dir.join(name))?;
            FontVec::try_from_vec(bytes).map_err(|e| std::io::Error::other(e.to_string()))
        };
        Ok(Self {
            sans: read("Geist-Regular.ttf")?,
            medium: read("Geist-Medium.ttf")?,
            mono: read("GeistMono-Regular.ttf")?,
        })
    }
}

/// How text is smoothed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Smoothing {
    /// One coverage for the whole pixel.
    Grey,
    /// One coverage per colour stripe, red first.
    Rgb,
    /// One coverage per colour stripe, blue first.
    Bgr,
}

/// A picture being drawn.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
}

impl Picture {
    pub fn new(width: u32, height: u32, background: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![background; (width * height) as usize],
        }
    }

    /// Fills a rectangle, clipped to the picture.
    pub fn fill(&mut self, x: i32, y: i32, w: u32, h: u32, color: u32) {
        self.gradient(x, y, w, h, color, color);
    }

    /// Fills a rectangle graded from `top` to `bottom`.
    pub fn gradient(&mut self, x: i32, y: i32, w: u32, h: u32, top: u32, bottom: u32) {
        let x0 = x.clamp(0, self.width as i32) as u32;
        let x1 = (x + w as i32).clamp(0, self.width as i32) as u32;
        for row in 0..h {
            let py = y + row as i32;
            if py < 0 || py >= self.height as i32 {
                continue;
            }
            let c = mix(top, bottom, row as f32 / h.max(2).saturating_sub(1) as f32);
            let start = (py as u32 * self.width) as usize;
            self.pixels[start + x0 as usize..start + x1 as usize].fill(c);
        }
    }

    /// A one-pixel border.
    pub fn border(&mut self, x: i32, y: i32, w: u32, h: u32, color: u32) {
        self.fill(x, y, w, 1, color);
        self.fill(x, y + h as i32 - 1, w, 1, color);
        self.fill(x, y, 1, h, color);
        self.fill(x + w as i32 - 1, y, 1, h, color);
    }

    /// Blends `color` over the pixel at `x`, `y` with a coverage per channel.
    fn blend(&mut self, x: i32, y: i32, color: u32, cover: [f32; 3]) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let i = (y as u32 * self.width + x as u32) as usize;
        let (bg, fg) = (channels(self.pixels[i]), channels(color));
        let c = |k: usize| {
            (bg[k] + (fg[k] - bg[k]) * cover[k])
                .round()
                .clamp(0.0, 255.0) as u8
        };
        self.pixels[i] = rgb(c(0), c(1), c(2));
    }

    /// An anti-aliased disc.
    pub fn disc(&mut self, cx: f32, cy: f32, r: f32, color: u32) {
        let (x0, x1) = ((cx - r - 1.0) as i32, (cx + r + 1.0) as i32);
        let (y0, y1) = ((cy - r - 1.0) as i32, (cy + r + 1.0) as i32);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                let c = (r + 0.5 - d).clamp(0.0, 1.0);
                if c > 0.0 {
                    self.blend(x, y, color, [c; 3]);
                }
            }
        }
    }

    /// Draws `text` from `x` on `baseline` and returns where it ends.
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        font: &FontVec,
        size: f32,
        x: f32,
        baseline: f32,
        text: &str,
        color: u32,
        smoothing: Smoothing,
    ) -> f32 {
        let k = if smoothing == Smoothing::Grey { 1 } else { 3 };
        let scale = PxScale {
            x: size * k as f32,
            y: size,
        };
        let scaled = font.as_scaled(scale);
        let cw = self.width as usize * k + 4;
        let mut cover = vec![0f32; cw * self.height as usize];
        let mut pen = x * k as f32;
        let mut prev = None;
        // The rows and stripes the glyphs touched.
        let (mut top, mut bottom, mut left, mut right) = (usize::MAX, 0, usize::MAX, 0);
        for ch in text.chars() {
            let id = scaled.glyph_id(ch);
            if let Some(p) = prev {
                pen += scaled.kern(p, id);
            }
            let glyph = id.with_scale_and_position(scale, point(pen, baseline));
            if let Some(outline) = font.outline_glyph(glyph) {
                let b = outline.px_bounds();
                outline.draw(|gx, gy, c| {
                    let px = b.min.x as i64 + i64::from(gx) + 2;
                    let py = b.min.y as i64 + i64::from(gy);
                    if px >= 0 && py >= 0 && (px as usize) < cw && py < i64::from(self.height) {
                        let (px, py) = (px as usize, py as usize);
                        cover[py * cw + px] = (cover[py * cw + px] + c).min(1.0);
                        (top, bottom) = (top.min(py), bottom.max(py));
                        (left, right) = (left.min(px), right.max(px));
                    }
                });
            }
            pen += scaled.h_advance(id);
            prev = Some(id);
        }
        // Subpixel smoothing spreads each stripe over its neighbours, as
        // displays' text renderers do to limit colour fringes.
        const TAPS: [f32; 5] = [1.0 / 9.0, 2.0 / 9.0, 3.0 / 9.0, 2.0 / 9.0, 1.0 / 9.0];
        if top > bottom {
            return pen / k as f32;
        }
        let (x0, x1) = (
            (left.saturating_sub(4)) / k,
            ((right + 4) / k).min(self.width as usize - 1),
        );
        for y in top..=bottom {
            let row = &cover[y * cw..(y + 1) * cw];
            for x in x0..=x1 {
                let c = match smoothing {
                    Smoothing::Grey => [row[x + 2]; 3],
                    _ => {
                        let stripe = |s: usize| -> f32 {
                            let at = x * 3 + s + 2;
                            TAPS.iter()
                                .enumerate()
                                .map(|(t, w)| row.get(at + t - 2).copied().unwrap_or(0.0) * w)
                                .sum()
                        };
                        let c = [stripe(0), stripe(1), stripe(2)];
                        if smoothing == Smoothing::Bgr {
                            [c[2], c[1], c[0]]
                        } else {
                            c
                        }
                    }
                };
                if c.iter().any(|v| *v > 0.0) {
                    self.blend(x as i32, y as i32, color, c);
                }
            }
        }
        pen / k as f32
    }

    /// How wide `text` would be.
    pub fn measure(font: &FontVec, size: f32, text: &str) -> f32 {
        let scaled = font.as_scaled(PxScale::from(size));
        text.chars()
            .map(|c| scaled.h_advance(scaled.glyph_id(c)))
            .sum()
    }

    /// How many different colours the picture holds, counting up to `limit`.
    pub fn colours_up_to(&self, limit: usize) -> usize {
        let mut seen: Vec<u32> = Vec::new();
        for &p in &self.pixels {
            if !seen.contains(&p) {
                seen.push(p);
                if seen.len() >= limit {
                    break;
                }
            }
        }
        seen.len()
    }
}
