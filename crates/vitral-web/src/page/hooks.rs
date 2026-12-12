// SPDX-License-Identifier: AGPL-3.0-only
//! Functions for automated tests and measurements: what the page and the
//! link side hold, asked from outside.

use std::cell::RefCell;

use wasm_bindgen::prelude::*;

use super::{running, Drawing, LinkSide};
use crate::bridge;

/// The language the page speaks, one of [`crate::lang::LANGUAGES`]: the
/// first of the browser's languages (`navigator.languages`) the page knows,
/// else English. `www/lang.js` chooses the same for the page's scripts.
#[wasm_bindgen(js_name = pageLanguage)]
pub fn page_language() -> String {
    language().to_owned()
}

/// [`page_language`], for the page's own use.
pub(super) fn language() -> &'static str {
    let Some(navigator) = web_sys::window().map(|w| w.navigator()) else {
        return crate::lang::pick([]);
    };
    let mut tags: Vec<String> = navigator
        .languages()
        .iter()
        .filter_map(|tag| tag.as_string())
        .collect();
    if tags.is_empty() {
        tags.extend(navigator.language());
    }
    crate::lang::pick(tags.iter().map(String::as_str))
}

thread_local! {
    /// The browser's last answer about the local network, as
    /// [`local_network`] was given it; empty before any.
    static LOCAL_NETWORK: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Tells the page and the link side whether the browser lets the page reach
/// the local network (`state`: "granted", "prompt" or "denied"), as
/// `www/main.js` reads it once the page started and each time it changes.
#[wasm_bindgen(js_name = localNetwork)]
pub fn local_network(state: &str) {
    LOCAL_NETWORK.with(|kept| state.clone_into(&mut kept.borrow_mut()));
    if let Some(page) = running() {
        page.borrow_mut()
            .post_link(bridge::message(bridge::LOCAL_NETWORK, &[state.into()]));
    }
}

/// The browser's last answer about the local network ([`local_network`]),
/// or `None` before any.
pub(super) fn local_network_state() -> Option<String> {
    LOCAL_NETWORK.with(|kept| Some(kept.borrow().clone()).filter(|s| !s.is_empty()))
}

/// Tells the link side how many pictures a second the screen shows, as
/// `www/main.js` measured it, for a sender that sets the rate of a screen
/// it makes for the device.
#[wasm_bindgen(js_name = displayRate)]
pub fn display_rate(hz: f64) {
    super::worker::remember_display_rate(hz);
    if let Some(page) = running() {
        page.borrow_mut()
            .post_link(bridge::message(bridge::DISPLAY_RATE, &[hz.into()]));
    }
}

/// Asks the link side `what`, for tests: a promise of the answer.
fn query(what: &str, extra: JsValue) -> js_sys::Promise {
    js_sys::Promise::new(&mut |resolve, _| {
        let Some(page) = running() else {
            let _ = resolve.call1(&JsValue::NULL, &JsValue::NULL);
            return;
        };
        let mut p = page.borrow_mut();
        let id = p.next_query;
        p.next_query += 1;
        p.queries.insert(id, resolve);
        p.post_link(bridge::message(
            bridge::QUERY,
            &[id.into(), what.into(), extra.clone()],
        ));
    })
}

/// The last composed picture of the shown output, without the cursor, as
/// RGBA bytes: a promise; for automated tests that compare it with the
/// sender's.
#[wasm_bindgen]
pub fn picture() -> js_sys::Promise {
    query("picture", JsValue::NULL)
}

/// The full picture of the shown output, cursor included unless the page
/// shows the cursor itself, as RGBA bytes: what the canvas should show; a
/// promise, for automated tests of partial redraws.
#[wasm_bindgen]
pub fn presented() -> js_sys::Promise {
    query("presented", JsValue::NULL)
}

/// Time spent on received records since the page started, in
/// milliseconds: records, receiving, composing, converting, then the
/// number of pixels drawn, then uploading, which the page itself does. A
/// promise, for measurements.
#[wasm_bindgen]
pub fn timings() -> js_sys::Promise {
    let upload = running().map_or(0.0, |p| p.borrow().upload);
    query("timings", upload.into())
}

/// When the first picture showed, in milliseconds since the page started
/// (null before it), and how many links the page opened: a promise, for
/// automated tests of how soon the screen shows.
#[wasm_bindgen]
pub fn startup() -> js_sys::Promise {
    query("startup", JsValue::NULL)
}

/// What the link side does now: chunks read and how long ago the last was,
/// messages to apply, whether it waits for a video picture and how long it
/// waited in all, the most frames a decoder had waiting, how often one fell
/// behind, and the pixels the page has still to draw ([`crate::pace`]). A
/// promise, for automated tests.
#[wasm_bindgen(js_name = linkState)]
pub fn link_state() -> js_sys::Promise {
    query("link-state", JsValue::NULL)
}

/// Video frames handed to the browser's decoders since the page started:
/// a promise, for automated tests.
#[wasm_bindgen(js_name = videoFrames)]
pub fn video_frames() -> js_sys::Promise {
    query("video-frames", JsValue::NULL)
}

/// How evenly the videos drawn straight show ([`crate::cadence`]): the
/// pictures the page was given, those replaced before it showed them, then
/// the milliseconds between two shown. For automated tests and measurements.
#[wasm_bindgen(js_name = videoCadence)]
pub fn video_cadence() -> Vec<f64> {
    running().map_or_else(Vec::new, |p| p.borrow().cadence.report())
}

/// How the sound fares ([`vitral_receiver_core::jitter::Jitter::note`]),
/// and whether it comes on the audio lane; null before it plays. A promise,
/// for automated tests and measurements.
#[wasm_bindgen(js_name = audioNote)]
pub fn audio_note() -> js_sys::Promise {
    query("audio", JsValue::NULL)
}

/// The link to the sender: "webtransport" or "websocket"; a promise, for
/// automated tests.
#[wasm_bindgen(js_name = transport)]
pub fn transport_kind() -> js_sys::Promise {
    query("transport", JsValue::NULL)
}

/// The pixels the canvas shows, RGBA, top row first; for automated tests.
#[wasm_bindgen]
pub fn shown() -> Option<Vec<u8>> {
    let page = running()?;
    let p = page.borrow();
    let (w, h) = p.size;
    match &p.drawing {
        Drawing::Gl(surface) => Some(surface.read()),
        // What shows: the canvas, and the cursor's layer over it.
        Drawing::Canvas(context) => super::pointer::over(&p.document, &p.canvas)
            .unwrap_or_else(|| context.clone())
            .get_image_data(0.0, 0.0, f64::from(w), f64::from(h))
            .ok()
            .map(|d| d.data().0),
    }
}

/// True while the page keeps the screen on; for automated tests.
#[wasm_bindgen(js_name = keptAwake)]
pub fn kept_awake() -> bool {
    running().is_some_and(|p| p.borrow().awake.held())
}

/// How the canvas is drawn: "webgl" or "2d"; for automated tests.
#[wasm_bindgen]
pub fn renderer() -> String {
    match running().map(|p| matches!(p.borrow().drawing, Drawing::Gl(_))) {
        Some(true) => "webgl".into(),
        _ => "2d".into(),
    }
}

/// Where the link runs: "worker", "page", or "starting" while a worker
/// starts; for automated tests.
#[wasm_bindgen(js_name = engine)]
pub fn engine_place() -> String {
    match running().map(|p| match p.borrow().link {
        LinkSide::Starting(..) => "starting",
        LinkSide::Worker(_) => "worker",
        LinkSide::Page(_) => "page",
    }) {
        Some(name) => name.into(),
        None => String::new(),
    }
}
