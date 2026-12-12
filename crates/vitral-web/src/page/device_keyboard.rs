// SPDX-License-Identifier: AGPL-3.0-only
//! Where the device's keyboard is. The page asks for the keyboard to come
//! over it (`interactive-widget=overlays-content`), so that the picture
//! keeps its size; Chrome then leaves the visible part of the page as it
//! was, and says the keyboard's place only through its own interface
//! (`navigator.virtualKeyboard`, its `geometrychange`). Browsers without it,
//! as Safari, shrink the visible part of the page instead. The keyboard's
//! height is the larger of the two, so that the corner menu sits above the
//! keyboard, not under it, and comes down when it goes.

use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Event, EventTarget, Window};

use super::{input::listen, Page, Shared};

/// `navigator.virtualKeyboard`, where the browser has it.
fn virtual_keyboard(window: &Window) -> Option<JsValue> {
    let keyboard =
        js_sys::Reflect::get(&window.navigator(), &JsValue::from_str("virtualKeyboard")).ok()?;
    (!keyboard.is_undefined() && !keyboard.is_null()).then_some(keyboard)
}

/// The height, in CSS pixels, that the browser's own interface says the
/// device's keyboard covers; 0 without it, or with the keyboard closed.
pub(super) fn reported_height(window: &Window) -> f64 {
    let Some(keyboard) = virtual_keyboard(window) else {
        return 0.0;
    };
    let height = js_sys::Reflect::get(&keyboard, &JsValue::from_str("boundingRect"))
        .and_then(|rect| js_sys::Reflect::get(&rect, &JsValue::from_str("height")))
        .ok()
        .and_then(|h| h.as_f64());
    sane(height)
}

/// [`reported_height`] of the page's window.
pub(super) fn reported_height_now() -> f64 {
    web_sys::window().map_or(0.0, |w| reported_height(&w))
}

/// A height as the page may use it: finite and not negative, else 0.
fn sane(height: Option<f64>) -> f64 {
    match height {
        Some(h) if h.is_finite() && h > 0.0 => h,
        _ => 0.0,
    }
}

/// The keyboard's height from the two ways of telling it: what is left out
/// of the visible part of the page, and what the browser reports.
pub(super) fn covering(left_out: f64, reported: f64) -> f64 {
    sane(Some(left_out)).max(sane(Some(reported)))
}

/// Follows the device's keyboard: the visible part of the page resizing,
/// and the browser's own report of the keyboard moving. Either one places
/// the corner menu and the view again.
pub(super) fn attach(page: &Shared) -> Result<(), JsValue> {
    let Some(window) = web_sys::window() else {
        return Ok(());
    };
    if let Some(viewport) = window.visual_viewport() {
        listen(&viewport, "resize", page, follow)?;
    }
    if let Some(keyboard) = virtual_keyboard(&window) {
        // The keyboard over the page, as the page's viewport asks, so
        // that the browser reports where it is.
        let _ = js_sys::Reflect::set(
            &keyboard,
            &JsValue::from_str("overlaysContent"),
            &JsValue::TRUE,
        );
        if let Ok(target) = keyboard.dyn_into::<EventTarget>() {
            listen(&target, "geometrychange", page, follow)?;
        }
    }
    Ok(())
}

fn follow(page: &mut Page, _: Event) {
    page.place_over_keyboard();
    page.follow_device_keyboard();
    page.refresh_view();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keyboard_reported_by_the_browser_counts_when_the_page_keeps_its_size() {
        assert_eq!(covering(0.0, 320.0), 320.0);
    }

    #[test]
    fn a_shrunk_page_counts_where_the_browser_reports_nothing() {
        assert_eq!(covering(300.0, 0.0), 300.0);
    }

    #[test]
    fn the_larger_of_the_two_wins() {
        assert_eq!(covering(280.0, 300.0), 300.0);
        assert_eq!(covering(310.0, 300.0), 310.0);
    }

    #[test]
    fn no_keyboard_and_nonsense_heights_are_none() {
        assert_eq!(covering(0.0, 0.0), 0.0);
        assert_eq!(covering(-12.0, f64::NAN), 0.0);
        assert_eq!(covering(f64::INFINITY, -1.0), 0.0);
        assert_eq!(sane(None), 0.0);
    }
}
