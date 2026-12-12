// SPDX-License-Identifier: AGPL-3.0-only
//! The cursor, kept apart from the composed picture and drawn on top so
//! moving it never requires recomposition, or left out when the
//! application shows the cursor itself.
//!
//! A sender may send a picture at a higher resolution than the output
//! (`CursorDensity`), such as a 48-pixel cursor drawn in 192 pixels. The
//! receiver draws it at its size on the output, averaged down, and gives
//! the application the fine picture so it can enlarge it sharply where it
//! shows the output scaled up.

use crate::draw::clip;
use crate::Receiver;

/// The cursor's picture, as the sender last sent it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorImage<'a> {
    /// Width of the picture, in picture pixels.
    pub width: u32,
    /// Height of the picture, in picture pixels.
    pub height: u32,
    /// Horizontal position of the hotspot, in picture pixels.
    pub hot_x: u32,
    /// Vertical position of the hotspot, in picture pixels.
    pub hot_y: u32,
    /// Picture pixels per output pixel along each side: 1, or more for a
    /// picture finer than the output.
    pub density: u32,
    /// ARGB8888 with straight alpha, row-major.
    pub pixels: &'a [u32],
    /// Changes whenever the sender sends a new picture.
    pub serial: u64,
}

impl Receiver {
    /// The cursor's picture, once the sender sent one: the fine picture if
    /// there is one, else the picture at the output's size.
    pub fn cursor_image(&self) -> Option<CursorImage<'_>> {
        let c = &self.cursor;
        if let Some(f) = &c.fine {
            return Some(CursorImage {
                width: f.size.0,
                height: f.size.1,
                hot_x: f.hot.0,
                hot_y: f.hot.1,
                density: u32::from(f.density),
                pixels: &f.pixels,
                serial: self.cursor_serial,
            });
        }
        (!c.pixels.is_empty()).then_some(CursorImage {
            width: c.width,
            height: c.height,
            hot_x: c.hot_x,
            hot_y: c.hot_y,
            density: 1,
            pixels: &c.pixels,
            serial: self.cursor_serial,
        })
    }

    /// Sets whether the application shows the cursor itself, as a local
    /// pointer that follows the user's hand without delay. While it does,
    /// the picture leaves the cursor out, and cursor moves change nothing on
    /// screen.
    pub fn set_cursor_local(&mut self, local: bool) {
        if local == self.cursor_local {
            return;
        }
        // The cursor's area appears in or disappears from the picture.
        self.cursor_local = false;
        self.cursor_damage();
        self.cursor_local = local;
    }

    /// Returns true if the picture leaves the cursor out
    /// ([`Receiver::set_cursor_local`]).
    pub fn cursor_local(&self) -> bool {
        self.cursor_local
    }

    /// The top-left corner of the cursor in the picture of `output`, when
    /// the picture includes the cursor. An application that draws over the
    /// picture, such as a video straight from its decoder, draws the cursor
    /// again there, on top.
    pub fn cursor_drawn_at(&self, output: u16) -> Option<(i32, i32)> {
        self.cursor_drawn_on(output)
            .then(|| self.cursor_top_left())
            .flatten()
    }

    /// The top-left corner of the cursor on `output` while it is visible
    /// there, whether or not the picture includes it: for receivers that
    /// draw the cursor themselves on the GPU.
    pub fn cursor_at(&self, output: u16) -> Option<(i32, i32)> {
        let c = &self.cursor;
        (c.visible && c.output == output && !c.pixels.is_empty())
            .then(|| self.cursor_top_left())
            .flatten()
    }

    /// The cursor's position less its hotspot.
    fn cursor_top_left(&self) -> Option<(i32, i32)> {
        let c = &self.cursor;
        Some((
            c.x.saturating_sub(i32::try_from(c.hot_x).unwrap_or(0)),
            c.y.saturating_sub(i32::try_from(c.hot_y).unwrap_or(0)),
        ))
    }

    /// Returns true if the picture of `output` includes the cursor.
    pub(crate) fn cursor_drawn_on(&self, output: u16) -> bool {
        let c = &self.cursor;
        !self.cursor_local && c.visible && c.output == output && !c.pixels.is_empty()
    }

    /// Records that the cursor's area changed on screen. The cursor is not
    /// part of the composed picture, so nothing is composed again.
    pub(crate) fn cursor_damage(&mut self) {
        let c = &self.cursor;
        if self.cursor_local || !c.visible || c.pixels.is_empty() {
            return;
        }
        let (x, y) = (
            c.x.saturating_sub(c.hot_x as i32),
            c.y.saturating_sub(c.hot_y as i32),
        );
        let (w, h) = (c.width, c.height);
        let Some(o) = self.outputs.get_mut(&c.output) else {
            return;
        };
        if let Some(part) = clip(x, y, w, h, o.width, o.height) {
            let r = part.target_rect();
            o.shown = Some(o.shown.map_or(r, |p| p.union(r)));
        }
    }
}

/// A cursor picture with `density` picture pixels per output pixel along
/// each side.
pub(crate) struct Fine {
    pub(crate) density: u8,
    pub(crate) size: (u32, u32),
    pub(crate) hot: (u32, u32),
    pub(crate) pixels: Vec<u32>,
}

/// A cursor picture at the output's own size.
pub(crate) struct Shown {
    pub(crate) size: (u32, u32),
    pub(crate) hot: (u32, u32),
    pub(crate) pixels: Vec<u32>,
}

impl Fine {
    /// The picture at the output's size, and the fine picture itself if its
    /// density is above 1.
    pub(crate) fn shown(self) -> (Shown, Option<Fine>) {
        let d = u32::from(self.density.max(1));
        if d == 1 {
            let shown = Shown {
                size: self.size,
                hot: self.hot,
                pixels: self.pixels,
            };
            return (shown, None);
        }
        let (w, h) = self.size;
        let (sw, sh) = (w.div_ceil(d), h.div_ceil(d));
        let mut pixels = Vec::with_capacity((sw * sh) as usize);
        for y in 0..sh {
            for x in 0..sw {
                pixels.push(average(&self.pixels, w, h, (x * d, y * d), d));
            }
        }
        let shown = Shown {
            size: (sw, sh),
            hot: ((self.hot.0 / d).min(sw - 1), (self.hot.1 / d).min(sh - 1)),
            pixels,
        };
        (shown, Some(self))
    }
}

/// The average of the `d` by `d` pixels of `pixels` (`w` by `h`) starting
/// at `at`, weighted by alpha so that transparent pixels darken nothing.
fn average(pixels: &[u32], w: u32, h: u32, at: (u32, u32), d: u32) -> u32 {
    let mut sum = [0u64; 4];
    let mut count = 0u64;
    for y in at.1..(at.1 + d).min(h) {
        for x in at.0..(at.0 + d).min(w) {
            let p = pixels[(y * w + x) as usize];
            let alpha = u64::from(p >> 24);
            sum[0] += alpha;
            for (i, shift) in [(1, 16), (2, 8), (3, 0)] {
                sum[i] += u64::from((p >> shift) & 0xFF) * alpha;
            }
            count += 1;
        }
    }
    if sum[0] == 0 || count == 0 {
        return 0;
    }
    let channel = |v: u64| ((v + sum[0] / 2) / sum[0]).min(255) as u32;
    let alpha = ((sum[0] + count / 2) / count).min(255) as u32;
    (alpha << 24) | (channel(sum[1]) << 16) | (channel(sum[2]) << 8) | channel(sum[3])
}
