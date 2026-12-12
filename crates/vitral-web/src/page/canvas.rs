// SPDX-License-Identifier: AGPL-3.0-only
//! How the page asks for its canvas, and what the browser gives.

use js_sys::{Uint8Array, Uint8ClampedArray};
use vitral_proto::Rect;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{HtmlCanvasElement, ImageData};

use super::{Drawing, Page};
use crate::bridge;

/// An opaque canvas. WebGL draws the whole picture at every present, so
/// its backbuffer need not be kept, which would cost a copy a frame.
/// `desynchronized` asks the browser to show what is drawn without
/// waiting for the rest of the page, a frame or more sooner (`?desync=1`,
/// tried against the page's response time, [`super::response`]).
pub(super) fn canvas_hints(desynchronized: bool) -> Result<js_sys::Object, JsValue> {
    let hints = js_sys::Object::new();
    js_sys::Reflect::set(&hints, &"alpha".into(), &false.into())?;
    js_sys::Reflect::set(&hints, &"preserveDrawingBuffer".into(), &false.into())?;
    js_sys::Reflect::set(&hints, &"desynchronized".into(), &desynchronized.into())?;
    Ok(hints)
}

/// Whether the browser draws `canvas`, made with the hint, desynchronized:
/// what its context says of itself, where it says.
pub(super) fn drawn_desynchronized(canvas: &HtmlCanvasElement, drawing: &Drawing) -> Option<bool> {
    let kind = match drawing {
        Drawing::Gl(_) => "webgl",
        Drawing::Canvas(_) => "2d",
    };
    let context: JsValue = canvas.get_context(kind).ok()??.into();
    let attributes = js_sys::Reflect::get(&context, &"getContextAttributes".into()).ok()?;
    let attributes = attributes
        .dyn_ref::<js_sys::Function>()?
        .call0(&context)
        .ok()?;
    js_sys::Reflect::get(&attributes, &"desynchronized".into())
        .ok()?
        .as_bool()
}

/// Says in the sender's log, beside the response times it is tried
/// against, that the canvas was asked to draw desynchronized and whether
/// the browser does.
pub(super) fn say(page: &mut Page, asked: bool, drawn: Option<bool>) {
    if asked {
        let line = format!(
            "vitral: the canvas was asked to draw desynchronized; the browser says {drawn:?}"
        );
        page.post_link(bridge::message(bridge::NOTE, &[line.into()]));
    }
}

impl Page {
    /// Puts a changed area on the canvas.
    pub(super) fn draw(&mut self, area: Rect, pixels: &Uint8Array) {
        let started = bridge::now();
        slowed(area);
        let mut gl_drawn = false;
        match &self.drawing {
            Drawing::Gl(surface) => {
                if !surface.lost() {
                    surface.draw(area, pixels);
                    gl_drawn = true;
                }
            }
            Drawing::Canvas(context) => {
                let clamped = Uint8ClampedArray::new_with_byte_offset_and_length(
                    &pixels.buffer(),
                    pixels.byte_offset(),
                    pixels.length(),
                );
                if let Ok(image) =
                    ImageData::new_with_js_u8_clamped_array_and_sh(&clamped, area.w, area.h)
                {
                    let _ = context.put_image_data(&image, f64::from(area.x), f64::from(area.y));
                }
            }
        }
        self.upload += bridge::now() - started;
        self.picture_changed();
        if gl_drawn {
            self.schedule_present();
        }
    }
}

thread_local! {
    /// For tests only: `?slow-page=N` makes the page take N ms more to draw
    /// each million pixels of a change or a video picture, as a slow
    /// tablet's page does (scripts/stall-test.cjs).
    static SLOW_MS: f64 = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .and_then(|s| {
            let at = s.find("slow-page=")? + "slow-page=".len();
            s[at..].split('&').next()?.parse().ok()
        })
        .unwrap_or(0.0);
}

/// Holds the page as long as `?slow-page=N` asks for drawing `area`.
pub(super) fn slowed(area: Rect) {
    let ms = SLOW_MS.with(|s| *s) * f64::from(area.w) * f64::from(area.h) / 1e6;
    if ms > 0.0 {
        let until = bridge::now() + ms;
        while bridge::now() < until {}
    }
}
