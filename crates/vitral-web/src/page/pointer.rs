// SPDX-License-Identifier: AGPL-3.0-only
//! The sender's cursor on a 2D canvas, drawn on a canvas of its own laid
//! over the picture (`#pointer`): drawn in the picture, it went under the
//! videos drawn straight, and each move drew again the square below it,
//! which below a video is older than the video. (With WebGL the cursor is
//! drawn on the GPU over everything.) The layer has the picture's size and
//! is shown as the picture is, zoom included, so the cursor lands where the
//! sender put it.

use std::cell::RefCell;

use wasm_bindgen::{Clamped, JsCast};
use web_sys::{CanvasRenderingContext2d, Document, HtmlCanvasElement, ImageData};

use super::cursor::CursorPicture;

/// The layer, its picture's size, the cursor's picture, and where it was
/// last drawn.
struct Pointer {
    canvas: HtmlCanvasElement,
    context: CanvasRenderingContext2d,
    sprite: Option<(u64, HtmlCanvasElement)>,
    drawn: Option<(f64, f64, f64, f64)>,
    at: Option<(i32, i32)>,
}

thread_local! {
    static POINTER: RefCell<Option<Pointer>> = const { RefCell::new(None) };
}

/// The layer, made the first time and laid over the picture `screen`.
fn layer(document: &Document, screen: &HtmlCanvasElement) -> Option<()> {
    if POINTER.with(|p| p.borrow().is_some()) {
        return Some(());
    }
    let canvas: HtmlCanvasElement = document.create_element("canvas").ok()?.dyn_into().ok()?;
    canvas.set_id("pointer");
    screen.after_with_node_1(&canvas).ok()?;
    let context = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    POINTER.with(|p| {
        *p.borrow_mut() = Some(Pointer {
            canvas,
            context,
            sprite: None,
            drawn: None,
            at: None,
        })
    });
    Some(())
}

/// Draws the cursor `picture` with its top-left corner at `at` of the
/// picture `screen` shows, or none where `at` is `None`.
pub(super) fn show(
    document: &Document,
    screen: &HtmlCanvasElement,
    picture: Option<&CursorPicture>,
    at: Option<(i32, i32)>,
) {
    if layer(document, screen).is_none() {
        return;
    }
    POINTER.with(|p| {
        let mut p = p.borrow_mut();
        let Some(p) = p.as_mut() else {
            return;
        };
        let size = (screen.width(), screen.height());
        if (p.canvas.width(), p.canvas.height()) != size {
            p.canvas.set_width(size.0);
            p.canvas.set_height(size.1);
            p.drawn = None;
        }
        if let Some((x, y, w, h)) = p.drawn.take() {
            p.context.clear_rect(x, y, w, h);
        }
        p.at = at;
        let (Some(picture), Some((x, y))) = (picture, at) else {
            return;
        };
        if p.sprite.as_ref().map(|(serial, _)| *serial) != Some(picture.serial) {
            p.sprite = sprite(document, picture).map(|c| (picture.serial, c));
        }
        let Some((_, sprite)) = &p.sprite else {
            return;
        };
        // As large as on the computer, from its fine pixels.
        let (x, y, w, h) = picture.placed((x, y), picture.scale());
        if p.context
            .draw_image_with_html_canvas_element_and_dw_and_dh(sprite, x, y, w, h)
            .is_ok()
        {
            p.drawn = Some((x.floor(), y.floor(), w.ceil() + 1.0, h.ceil() + 1.0));
        }
    });
}

/// Where the cursor was last put, for drawing it again with a new picture.
pub(super) fn at() -> Option<(i32, i32)> {
    POINTER.with(|p| p.borrow().as_ref().and_then(|p| p.at))
}

/// Shows the layer as the picture is shown: `transform` is the picture's.
pub(super) fn follow(transform: &str, eased: bool) {
    POINTER.with(|p| {
        if let Some(p) = p.borrow().as_ref() {
            let style = p.canvas.style();
            let _ = style.set_property("transition", if eased { "" } else { "none" });
            let _ = style.set_property("transform", transform);
        }
    });
}

/// The picture `screen` shows with the cursor's layer over it, on a canvas
/// of its own: what the page shows, for automated tests. `None` before the
/// layer is made.
pub(super) fn over(
    document: &Document,
    screen: &HtmlCanvasElement,
) -> Option<CanvasRenderingContext2d> {
    let canvas: HtmlCanvasElement = document.create_element("canvas").ok()?.dyn_into().ok()?;
    canvas.set_width(screen.width());
    canvas.set_height(screen.height());
    let context: CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    context
        .draw_image_with_html_canvas_element(screen, 0.0, 0.0)
        .ok()?;
    POINTER.with(|p| {
        let p = p.borrow();
        let p = p.as_ref()?;
        context
            .draw_image_with_html_canvas_element(&p.canvas, 0.0, 0.0)
            .ok()
    })?;
    Some(context)
}

/// The cursor's picture on a canvas of its own, to draw from.
fn sprite(document: &Document, picture: &CursorPicture) -> Option<HtmlCanvasElement> {
    let canvas: HtmlCanvasElement = document.create_element("canvas").ok()?.dyn_into().ok()?;
    canvas.set_width(picture.width);
    canvas.set_height(picture.height);
    let context: CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    let data = ImageData::new_with_u8_clamped_array_and_sh(
        Clamped(&picture.rgba),
        picture.width,
        picture.height,
    )
    .ok()?;
    context.put_image_data(&data, 0.0, 0.0).ok()?;
    Some(canvas)
}
