// SPDX-License-Identifier: AGPL-3.0-only
//! The cursor drawn on the GPU over the picture and the videos, from a
//! picture finer than the output where the computer sent one, with its hot
//! spot where it points.

use web_sys::WebGlRenderingContext as Gl;

use super::{texture, Surface};

impl Surface {
    /// Sets the cursor's picture: `width` by `height`, RGBA with straight
    /// alpha.
    pub fn set_cursor(&mut self, width: u32, height: u32, rgba: &[u8]) {
        let texture = match self.cursor.take() {
            Some((texture, _)) => texture,
            None => match texture(&self.gl, Gl::LINEAR) {
                Ok(t) => t,
                Err(_) => return,
            },
        };
        self.gl.bind_texture(Gl::TEXTURE_2D, Some(&texture));
        let _ = self
            .gl
            .tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
                Gl::TEXTURE_2D,
                0,
                Gl::RGBA as i32,
                width as i32,
                height as i32,
                0,
                Gl::RGBA,
                Gl::UNSIGNED_BYTE,
                Some(rgba),
            );
        self.cursor = Some((texture, (width, height)));
    }

    /// Where the cursor's picture is drawn in the picture, or `None` when
    /// the page shows its own cursor or the cursor is hidden.
    pub fn place_cursor(&mut self, at: Option<(i32, i32)>) {
        self.cursor_at = at;
    }

    /// Draws each pixel of the cursor's picture over `zoom` pixels of the
    /// picture, around its hot spot `hot`, for a picture `density` pixels a
    /// side for each of the picture's.
    pub fn zoom_cursor(&mut self, zoom: f32, hot: (u32, u32), density: u32) {
        let d = density.max(1);
        // Where it points, from the hot spot: on the picture's own pixels.
        let point = ((hot.0 / d) as f32, (hot.1 / d) as f32);
        self.cursor_zoom = (zoom, (hot.0 as f32, hot.1 as f32), point);
    }

    /// Draws the cursor on the GPU over the picture and any video layers.
    pub(super) fn show_cursor(&self) {
        let (Some((texture, (cw, ch))), Some((x, y))) = (&self.cursor, self.cursor_at) else {
            return;
        };
        let gl = &self.gl;
        let (w, h) = (self.size.0.max(1) as f32, self.size.1.max(1) as f32);
        let (zoom, (hx, hy), (px, py)) = self.cursor_zoom;
        // Grown around the hot spot, which stays where the cursor points.
        let left = x as f32 + px - hx * zoom;
        let top_px = y as f32 + py - hy * zoom;
        let (cw, ch) = (*cw as f32 * zoom, *ch as f32 * zoom);
        let (x0, x1) = (left / w * 2.0 - 1.0, (left + cw) / w * 2.0 - 1.0);
        let (top, bottom) = (1.0 - top_px / h * 2.0, 1.0 - (top_px + ch) / h * 2.0);
        gl.uniform4f(self.place.as_ref(), x0, bottom, x1, top);
        gl.uniform1i(self.blended.as_ref(), 1);
        gl.bind_texture(Gl::TEXTURE_2D, Some(texture));
        gl.enable(Gl::BLEND);
        gl.blend_func(Gl::SRC_ALPHA, Gl::ONE_MINUS_SRC_ALPHA);
        gl.draw_arrays(Gl::TRIANGLE_STRIP, 0, 4);
        gl.disable(Gl::BLEND);
        gl.uniform1i(self.blended.as_ref(), 0);
    }
}
