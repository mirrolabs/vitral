// SPDX-License-Identifier: AGPL-3.0-only
//! The picture's place on the page: the canvas is laid out at the size
//! [`crate::fit`] chooses, from the top-left corner. Brief bars are ignored
//! so transient gestures never resample the picture, while persistent bars
//! (such as a status bar left visible after pulling down notifications) are
//! adopted after [`crate::fit::BAR_SUSTAINED_MS`]. The size is given to the
//! page's style as `--fit-w` and `--fit-h`.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use super::{Page, Shared};
use crate::bridge;
use crate::fit::{Decision, Fit, Screen};

thread_local! {
    /// The layout, and when a look at the window is already asked for.
    static FIT: RefCell<(Fit, Option<f64>)> = RefCell::new((Fit::default(), None));
}

/// Lays the picture out now, and again whenever the window or the screen
/// may have changed.
pub(super) fn attach(page: &Shared) -> Result<(), JsValue> {
    look(page);
    let window = page.borrow().window.clone();
    let document = page.borrow().document.clone();
    let targets: [(&web_sys::EventTarget, &str); 5] = [
        (&window, "resize"),
        (&window, "orientationchange"),
        (&window, "focus"),
        (&document, "fullscreenchange"),
        (&document, "visibilitychange"),
    ];
    for (target, name) in targets {
        let page = Rc::clone(page);
        let closure = Closure::<dyn FnMut()>::new(move || look(&page));
        target.add_event_listener_with_callback(name, closure.as_ref().unchecked_ref())?;
        closure.forget();
    }
    let blur = Closure::<dyn FnMut()>::new(|| {
        FIT.with(|f| f.borrow_mut().0.note_window_blur());
    });
    window.add_event_listener_with_callback("blur", blur.as_ref().unchecked_ref())?;
    blur.forget();
    Ok(())
}

/// Inner viewport size in CSS pixels.
fn viewport(window: &web_sys::Window) -> (f64, f64) {
    let inner = |v: Result<JsValue, JsValue>| v.ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
    (inner(window.inner_width()), inner(window.inner_height()))
}

/// True once when a system status bar stayed stuck while fullscreen remained
/// active, so a tap can switch the fullscreen target to re-hide system UI.
pub(super) fn should_resync_fullscreen(window: &web_sys::Window) -> bool {
    let scr = screen(window);
    let seen = viewport(window);
    FIT.with(|f| f.borrow_mut().0.should_resync_fullscreen(scr, seen))
}

/// The screen the page is on now.
fn screen(window: &web_sys::Window) -> Screen {
    let s = window.screen().ok();
    let side = |v: Option<i32>| f64::from(v.unwrap_or(0));
    Screen {
        width: side(s.as_ref().and_then(|s| s.width().ok())),
        height: side(s.as_ref().and_then(|s| s.height().ok())),
        ratio: window.device_pixel_ratio(),
        touch: window.navigator().max_touch_points() > 0,
    }
}

/// Looks at the window: lays the picture out again if [`Fit`] says so, or
/// looks again when it asks.
fn look(page: &Shared) {
    let (window, fullscreen) = {
        let p = page.borrow();
        (p.window.clone(), p.document.fullscreen_element().is_some())
    };
    let scr = screen(&window);
    let seen = viewport(&window);
    let now = bridge::now();
    let decision = FIT.with(|f| {
        let mut fit = f.borrow_mut();
        fit.0.note_fullscreen(scr, seen, fullscreen);
        fit.0.seen(now, scr, seen)
    });
    match decision {
        Decision::Keep => {}
        Decision::Take(w, h) => {
            if let Some(root) = page.borrow().document.document_element() {
                let style = root.unchecked_ref::<web_sys::HtmlElement>().style();
                let _ = style.set_property("--fit-w", &format!("{w}px"));
                let _ = style.set_property("--fit-h", &format!("{h}px"));
            }
            if let Ok(mut p) = page.try_borrow_mut() {
                laid_out(&mut p);
            }
        }
        Decision::Later(at) => {
            let asked = FIT.with(|f| f.borrow().1);
            if asked.is_some_and(|a| a <= at && a >= now) {
                return;
            }
            FIT.with(|f| f.borrow_mut().1 = Some(at));
            let page = Rc::clone(page);
            let again = Closure::once_into_js(move || {
                FIT.with(|f| f.borrow_mut().1 = None);
                look(&page);
            });
            bridge::set_timeout(again.unchecked_ref(), (at - now).ceil() as i32 + 1);
        }
    }
}

/// The picture was laid out again: the cursor follows the size it shows
/// at, and the view stays within it.
fn laid_out(p: &mut Page) {
    p.apply_cursor();
    p.refresh_view();
}
