// SPDX-License-Identifier: AGPL-3.0-only
//! Pixel operations: copying, clipping, drawing layers and the cursor, and
//! alpha blending.

use vitral_proto::Rect;

use crate::{Cursor, Layer};

pub(crate) fn bytes(width: u32, height: u32) -> u64 {
    u64::from(width) * u64::from(height) * 4
}

/// Writes `src` (rect.w x rect.h) into `dst` at `rect`.
pub(crate) fn blit(dst: &mut [u32], stride: u32, src: &[u32], rect: Rect) {
    let (stride, w) = (stride as usize, rect.w as usize);
    for (row, chunk) in src.chunks_exact(w).enumerate() {
        let start = (rect.y as usize + row) * stride + rect.x as usize;
        dst[start..start + w].copy_from_slice(chunk);
    }
}

/// The part of a surface that lies inside a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Clipped {
    /// Top-left corner of the part, in the surface.
    pub(crate) src: (usize, usize),
    /// Top-left corner of the part, in the target.
    pub(crate) dst: (usize, usize),
    pub(crate) w: usize,
    pub(crate) h: usize,
}

impl Clipped {
    /// The part in the target, as a rectangle.
    pub(crate) fn target_rect(&self) -> Rect {
        Rect::new(
            self.dst.0 as u32,
            self.dst.1 as u32,
            self.w as u32,
            self.h as u32,
        )
    }
}

/// The part of a `w` x `h` surface placed at (`x`, `y`) that lies inside a
/// `width` x `height` target; `None` if no part does.
pub(crate) fn clip(x: i32, y: i32, w: u32, h: u32, width: u32, height: u32) -> Option<Clipped> {
    let (x, y) = (i64::from(x), i64::from(y));
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + i64::from(w)).min(i64::from(width));
    let y1 = (y + i64::from(h)).min(i64::from(height));
    if x0 >= x1 || y0 >= y1 {
        return None;
    }
    Some(Clipped {
        src: ((x0 - x) as usize, (y0 - y) as usize),
        dst: (x0 as usize, y0 as usize),
        w: (x1 - x0) as usize,
        h: (y1 - y0) as usize,
    })
}

/// Draws the part of layer `l` inside `area` of a `width` x `height` target.
pub(crate) fn draw_layer(target: &mut [u32], width: u32, height: u32, area: Rect, l: &Layer) {
    // The layer, clipped to the target, then to `area`.
    let Some(Clipped {
        src: (sx, sy),
        dst: (tx, ty),
        w,
        h,
    }) = clip(l.x, l.y, l.width, l.height, width, height)
    else {
        return;
    };
    let x0 = tx.max(area.x as usize);
    let y0 = ty.max(area.y as usize);
    let x1 = (tx + w).min((area.x + area.w) as usize);
    let y1 = (ty + h).min((area.y + area.h) as usize);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let (sx, sy) = (sx + x0 - tx, sy + y0 - ty);
    let cols = x1 - x0;
    for row in 0..y1 - y0 {
        let s = (sy + row) * l.width as usize + sx;
        let t = (y0 + row) * width as usize + x0;
        match &l.mask {
            None => target[t..t + cols].copy_from_slice(&l.pixels[s..s + cols]),
            // A video layer shows only in the tiles its mask names.
            Some(mask) => {
                for (a, b) in mask.runs(sy + row, sx, sx + cols) {
                    let (s, t) = (s + a - sx, t + a - sx);
                    target[t..t + b - a].copy_from_slice(&l.pixels[s..s + b - a]);
                }
            }
        }
    }
}

/// Draws the cursor into `target`, which holds `area` of its output.
pub(crate) fn draw_cursor(target: &mut [u32], area: Rect, c: &Cursor) {
    let x =
        c.x.saturating_sub(c.hot_x as i32)
            .saturating_sub(area.x as i32);
    let y =
        c.y.saturating_sub(c.hot_y as i32)
            .saturating_sub(area.y as i32);
    let Some(Clipped {
        src: (sx, sy),
        dst: (tx, ty),
        w,
        h,
    }) = clip(x, y, c.width, c.height, area.w, area.h)
    else {
        return;
    };
    for row in 0..h {
        for col in 0..w {
            let s = c.pixels[(sy + row) * c.width as usize + sx + col];
            let t = &mut target[(ty + row) * area.w as usize + tx + col];
            *t = blend_straight(s, *t);
        }
    }
}

/// Source-over blending of an ARGB8888 pixel with straight (not
/// premultiplied) alpha, as the protocol carries the cursor, onto an XRGB8888
/// pixel.
pub(crate) fn blend_straight(src: u32, dst: u32) -> u32 {
    let a = src >> 24;
    match a {
        0 => dst,
        255 => src & 0x00ff_ffff,
        _ => {
            let mix = |shift: u32| {
                let s = (src >> shift) & 0xff;
                let d = (dst >> shift) & 0xff;
                ((s * a + d * (255 - a) + 127) / 255) << shift
            };
            mix(16) | mix(8) | mix(0)
        }
    }
}
