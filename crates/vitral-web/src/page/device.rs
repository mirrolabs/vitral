// SPDX-License-Identifier: AGPL-3.0-only
//! What the page tells the link side about its device when it starts: the
//! name the sender shows for it, and the size of the screen a sender may
//! make for it ([`crate::convert`]).

use web_sys::Window;

/// The device's name, and its screen's size in pixels, `(0, 0)` where the
/// browser does not say. `model` is the device's model and `architecture`
/// its processor's ("arm"), where the browser says; `search`, the page's
/// options (`?max-side=`).
pub(super) fn describe(
    window: &Window,
    search: &str,
    model: Option<&str>,
    architecture: Option<&str>,
) -> (String, (u32, u32)) {
    let navigator = window.navigator();
    let user_agent = navigator.user_agent().unwrap_or_default();
    let touch_points = navigator.max_touch_points().max(0) as u32;
    let model_name = model.unwrap_or_default();
    let name = crate::convert::device_name(
        &user_agent,
        touch_points,
        model_name,
        architecture.unwrap_or_default(),
    );
    let screen = window.screen().ok().and_then(|s| {
        let w = f64::from(s.width().ok()?);
        let h = f64::from(s.height().ok()?);
        let dpr = window.device_pixel_ratio();
        let cap = crate::options::max_side_in(search).unwrap_or_else(|| {
            if crate::convert::is_tv_browser(&user_agent, model_name, touch_points, w, h, dpr) {
                crate::convert::TV_MAX_SCREEN_SIDE
            } else {
                crate::convert::MAX_SCREEN_SIDE
            }
        });
        crate::convert::screen_size_with_cap(w, h, dpr, cap)
    });
    (name, screen.unwrap_or((0, 0)))
}

/// True if the device points with a mouse, as far as the browser says
/// before any pointer moves; a phone or a tablet points with a finger.
pub(super) fn has_mouse(window: &Window) -> bool {
    window
        .match_media("(pointer: fine)")
        .ok()
        .flatten()
        .is_some_and(|m| m.matches())
}
