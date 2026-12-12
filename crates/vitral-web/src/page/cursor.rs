// SPDX-License-Identifier: AGPL-3.0-only
//! The cursor: the sender's picture shown as the page's own pointer while a
//! mouse drives the sender's, or the cursor the sender asked for.

use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, ImageData};

use super::Page;
use crate::bridge;

/// The sender's cursor picture, RGBA with straight alpha, `density` pixels
/// a side for each of the picture's.
pub(super) struct CursorPicture {
    pub(super) serial: u64,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) hot: (u32, u32),
    pub(super) rgba: Vec<u8>,
    pub(super) density: u32,
}

impl CursorPicture {
    /// How many pixels of the picture each of the cursor's takes: the
    /// cursor shows as large as on the computer, drawn from its fine pixels
    /// where the computer sent finer ones, so that it stays sharp.
    pub(super) fn scale(&self) -> f64 {
        1.0 / f64::from(self.density.max(1))
    }

    /// Where the cursor is drawn in the picture, as `x`, `y`, width and
    /// height, when the receiver puts its top-left corner at `at`: grown
    /// around its hot spot, which stays where it points.
    pub(super) fn placed(&self, at: (i32, i32), scale: f64) -> (f64, f64, f64, f64) {
        let d = self.density.max(1);
        let (hx, hy) = self.hot;
        let point = |at: i32, hot: u32| f64::from(at) + f64::from(hot / d) - f64::from(hot) * scale;
        (
            point(at.0, hx),
            point(at.1, hy),
            f64::from(self.width) * scale,
            f64::from(self.height) * scale,
        )
    }
}

impl Page {
    /// Shows the cursor. While the page drives the sender's pointer with a
    /// mouse over the picture, the page shows the sender's cursor picture as
    /// its own pointer: it follows the hand with no delay, and the picture
    /// leaves it out.
    /// Otherwise the cursor is drawn in the picture where the sender puts
    /// it, and the page shows the cursor the sender asked for; its own
    /// cursor is hidden only while its pointer moves the sender's: in the
    /// background, where hovering sends nothing, a hidden cursor would leave
    /// no cursor at all.
    /// On a touch screen, the page shows no pointer of its own: the
    /// sender's cursor is drawn in the picture where and while the sender
    /// shows it, as when the computer's own mouse moves onto a screen that
    /// extends it; Windows hides it while fingers touch.
    pub(super) fn apply_cursor(&mut self) {
        let drives = self.input_enabled && self.document.has_focus().unwrap_or(false);
        // Away from the picture the page's pointer moves nothing there: the
        // sender's cursor is drawn, wherever the sender's own mouse puts it.
        let local = if drives && self.mouse && self.over {
            self.local_cursor_css()
        } else {
            None
        };
        if self.told_local != Some(local.is_some()) {
            self.told_local = Some(local.is_some());
            self.post_link(bridge::message(
                bridge::CURSOR_LOCAL,
                &[local.is_some().into()],
            ));
        }
        let css = match local {
            Some(css) => css,
            None if self.shape == "none" && !drives => String::from("default"),
            None => self.shape.clone(),
        };
        if css != self.cursor_css {
            let _ = self.canvas.style().set_property("cursor", &css);
            self.cursor_css = css;
        }
    }

    /// The sender's cursor picture as a CSS cursor, at the size the canvas
    /// is shown at; `None` if there is no picture, or it is larger than the
    /// 128 pixels browsers accept for a cursor.
    fn local_cursor_css(&mut self) -> Option<String> {
        let image = self.cursor.as_ref()?;
        let shown = f64::from(self.canvas.client_width()) / f64::from(self.canvas.width().max(1));
        if !shown.is_finite() || shown <= 0.0 {
            return None;
        }
        // As large as on the computer, from its fine pixels.
        let scale = shown * image.scale();
        let size = |v: u32| ((f64::from(v) * scale).round() as u32).max(1);
        let (w, h) = (size(image.width), size(image.height));
        if w > 128 || h > 128 {
            return None;
        }
        if let Some((serial, cw, ch, css)) = &self.local_cursor {
            if (*serial, *cw, *ch) == (image.serial, w, h) {
                return Some(css.clone());
            }
        }
        let canvas = |w: u32, h: u32| -> Option<(HtmlCanvasElement, CanvasRenderingContext2d)> {
            let c: HtmlCanvasElement = self
                .document
                .create_element("canvas")
                .ok()?
                .dyn_into()
                .ok()?;
            c.set_width(w);
            c.set_height(h);
            let ctx = c.get_context("2d").ok()??.dyn_into().ok()?;
            Some((c, ctx))
        };
        let (source, source_ctx) = canvas(image.width, image.height)?;
        let data = ImageData::new_with_u8_clamped_array_and_sh(
            wasm_bindgen::Clamped(&image.rgba),
            image.width,
            image.height,
        )
        .ok()?;
        source_ctx.put_image_data(&data, 0.0, 0.0).ok()?;
        let (shown, shown_ctx) = canvas(w, h)?;
        shown_ctx
            .draw_image_with_html_canvas_element_and_dw_and_dh(
                &source,
                0.0,
                0.0,
                f64::from(w),
                f64::from(h),
            )
            .ok()?;
        let url = shown.to_data_url().ok()?;
        let hot = |v: u32, max: u32| ((f64::from(v) * scale).round() as u32).min(max - 1);
        let css = format!(
            "url({url}) {} {}, default",
            hot(image.hot.0, w),
            hot(image.hot.1, h)
        );
        self.local_cursor = Some((image.serial, w, h, css.clone()));
        Some(css)
    }
}

impl Page {
    /// How many pixels of the picture each of the cursor's takes
    /// ([`CursorPicture::scale`]).
    pub(super) fn cursor_zoom(&self) -> f64 {
        self.cursor.as_ref().map_or(1.0, CursorPicture::scale)
    }
}
