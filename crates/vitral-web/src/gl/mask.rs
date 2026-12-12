// SPDX-License-Identifier: AGPL-3.0-only
//! Masks of videos drawn straight: a tiny texture with one texel for each
//! square tile of the video, which the shader reads to draw the video only
//! in the tiles where it shows, the exact picture below showing elsewhere.

use vitral_proto::Rect;
use web_sys::{WebGlRenderingContext as Gl, WebGlTexture};

use super::Surface;

/// Where a video shows: one texel a tile, white where it shows.
pub(super) struct Mask {
    pub(super) texture: WebGlTexture,
    tile: u32,
    columns: u32,
    rows: u32,
}

impl Mask {
    /// How far across the mask the video's picture reaches: its tiles may
    /// run past the picture's right and bottom edges.
    pub(super) fn scale(&self, area: Rect) -> (f32, f32) {
        let across = |size: u32, count: u32| size as f32 / (count * self.tile).max(1) as f32;
        (across(area.w, self.columns), across(area.h, self.rows))
    }
}

/// One byte a tile, 255 where bit `i` of `bits` (least significant bit of
/// each byte first) is set.
fn texels(bits: &[u8], count: usize) -> Vec<u8> {
    (0..count)
        .map(|i| {
            let set = bits.get(i / 8).is_some_and(|b| b & (1 << (i % 8)) != 0);
            if set {
                255
            } else {
                0
            }
        })
        .collect()
}

impl Surface {
    /// Sets where video layer `layer` shows: `columns` by `rows` tiles of
    /// `tile` pixels, one bit each; a `tile` of 0 for the whole layer.
    pub fn set_video_mask(&mut self, layer: u32, tile: u32, columns: u32, rows: u32, bits: &[u8]) {
        if tile == 0 || columns == 0 || rows == 0 {
            if let Some(old) = self.masks.remove(&layer) {
                self.gl.delete_texture(Some(&old.texture));
            }
            return;
        }
        let texture = match self.masks.remove(&layer) {
            Some(old) => old.texture,
            None => match super::texture(&self.gl, Gl::NEAREST) {
                Ok(t) => t,
                Err(_) => return,
            },
        };
        let gl = &self.gl;
        let data = texels(bits, (columns * rows) as usize);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&texture));
        gl.pixel_storei(Gl::UNPACK_ALIGNMENT, 1);
        let _ = gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
            Gl::TEXTURE_2D,
            0,
            Gl::LUMINANCE as i32,
            columns as i32,
            rows as i32,
            0,
            Gl::LUMINANCE,
            Gl::UNSIGNED_BYTE,
            Some(&data),
        );
        gl.pixel_storei(Gl::UNPACK_ALIGNMENT, 4);
        self.masks.insert(
            layer,
            Mask {
                texture,
                tile,
                columns,
                rows,
            },
        );
    }
}
