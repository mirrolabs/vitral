// SPDX-License-Identifier: AGPL-3.0-only
//! Messages between the page and the link side, and what both need from
//! whichever global scope they run in, a window or a worker.
//!
//! A message is an array: a tag, then its arguments.
//!
//! Page to link side:
//! - [`MODULE`] module: the receiver's compiled code, for a worker to
//!   start from (`www/worker.js`), first.
//! - [`START`] WebSocket address, identity, trust, rgba, sender, device name,
//!   screen width, screen height, why 2D, when the page started, what it did
//!   before: start, once. The screen size is 0 when unknown.
//!   The WebSocket address is empty unless the sender served the page; the
//!   sender is the fragment of an address that names one, or empty.
//! - [`INPUT`] messages, each encoded as on the wire.
//! - [`CURSOR_LOCAL`] whether the page shows the cursor itself.
//! - [`QUERY`] id, what, extra: a question from a test, answered with
//!   [`ANSWER`].
//! - [`TAKE_BACK`]: connect again: after another device took the screen,
//!   for a new pairing code, or after [`HANG_UP`].
//! - [`HANG_UP`]: the user disconnects (the corner menu): the link closes
//!   and stays closed until [`TAKE_BACK`].
//! - [`SOUND`] port: the port to the page's sound (`www/sound.js`, which the corner menu drives),
//!   handed over.
//! - [`DISPLAY_RATE`] hz: how many pictures a second the screen shows, as
//!   the page measured it.
//! - [`LOCAL_NETWORK`] state: whether the browser lets the page reach the
//!   local network ("granted", "prompt", "denied"), as the page starts and
//!   when it changes.
//! - [`DRAWN`] pixels: the page drew a [`DRAW`] of that many pixels.
//! - [`VIDEO_SHOWN`] layer: the page showed a [`VIDEO`] picture of that
//!   layer. Changes and pictures wait on the link side while the page is
//!   behind ([`crate::pace`]).
//!
//! Link side to page:
//! - [`READY`]: the worker can take [`START`].
//! - [`SHOW`] what, detail: a status for the overlay, one of
//!   [`crate::status`]: the pairing code or the reason of a failure in
//!   detail, which is empty otherwise.
//! - [`TRUSTED`] trust: the device's trusted senders, to keep.
//! - [`PEER`] name: the computer's name, as it introduced itself in the
//!   handshake, once the link is secure.
//! - [`CONNECTED`] input, fingers, text, via, pen: a session started, whether
//!   it takes input, fingers as a touch screen, and typed text, how the
//!   link goes ("usb", "network", or "" over the WebSocket, which the page
//!   knows of itself), and whether it takes a pen; all false, and no via,
//!   when the link closes.
//! - [`OUTPUT`] output, width, height: the output shown, and its size.
//! - [`CURSOR`] serial, width, height, hot x, hot y, RGBA: a new picture.
//! - [`SHAPE`] name: the cursor the sender asked for, as a CSS name.
//! - [`CARET`] shown, x, y, width, height: where the text cursor is.
//! - [`VIDEO`] layer, x, y, width, height, picture: a decoded picture of a
//!   video layer drawn straight, to put at that place of the output.
//! - [`VIDEO_PLACE`] layer, x, y, width, height: a video layer drawn
//!   straight moved.
//! - [`VIDEO_GONE`] layer: a video layer is no longer drawn straight.
//! - [`VIDEO_MASK`] layer, tile, columns, rows, bits: where a video layer
//!   drawn straight shows, tile by tile; a tile of 0 for the whole layer.
//! - [`CURSOR_AT`] drawn, x, y: where the cursor's picture is drawn in the
//!   picture, which the page draws again over videos drawn straight.
//! - [`DRAW`] x, y, width, height, pixels: a changed area, as RGBA for the
//!   2D canvas or as received (XRGB8888, little-endian) for WebGL.
//! - [`BATCH`] messages: the messages of one turn of the link side that
//!   change the picture, to apply in order before the page presents.
//! - [`ANSWER`] id, value.
//! - [`PEN_TAKEN`] pen: whether the computer takes a pen, once its second
//!   word of features came; [`CONNECTED`] says false until then.
//! - [`FINGER_SCROLL`] taken: whether a finger's slide goes as its
//!   distance, which the computer scrolls as a touchpad's fingers do, once
//!   its second word of features came; [`CONNECTED`] says false until then.
//! - [`WINDOW_LIST`] windows, screens, here: the computer's windows and
//!   screens, in the shapes of the menu's hooks, and the index of the screen
//!   this device shows, or null (`page/windows.rs`).
//! - [`WINDOWS_AFTER_LOGIN`]: the computer lists its windows only once its
//!   user logs in again; the page says so where the list would show.
//! - [`SCREEN_OPTIONS`] options: how this device shows the desktop, in the
//!   shape of the menu's `setScreenOptions`.
//! - [`TEXT_FOCUS`] focused: a text field has the keyboard on this device's
//!   screen, or no longer.
//! - [`FAILED_SESSIONS`] count: WebTransport sessions of a link that did not
//!   open, which the browser counts against the page ([`crate::throttle`]).

use std::rc::Rc;

use js_sys::Array;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Window, WorkerGlobalScope};

pub const MODULE: &str = "module";
pub const START: &str = "start";
pub const INPUT: &str = "input";
pub const CURSOR_LOCAL: &str = "cursor-local";
pub const QUERY: &str = "query";
pub const TAKE_BACK: &str = "take-back";
pub const HANG_UP: &str = "hang-up";
/// The page is seen again after a while hidden: link again at once.
pub const RESUME: &str = "resume";
/// Page to link side: a note for the sender's log.
pub const NOTE: &str = "note";
/// Page to link side: the port to the page's sound.
pub const SOUND: &str = "sound";
/// Page to link side: the screen's rate.
pub const DISPLAY_RATE: &str = "display-rate";
/// Page to link side: the browser's answer about the local network.
pub const LOCAL_NETWORK: &str = "local-network";
/// Page to link side: a draw done.
pub const DRAWN: &str = "drawn";
/// Page to link side: a video picture shown.
pub const VIDEO_SHOWN: &str = "video-shown";
pub const READY: &str = "ready";
pub const SHOW: &str = "show";
pub const TRUSTED: &str = "trusted";
pub const PEER: &str = "peer";
pub const CONNECTED: &str = "connected";
pub const OUTPUT: &str = "output";
pub const CURSOR: &str = "cursor";
/// The certificates the computer names, for the page to keep.
pub const CERTIFICATES: &str = "certificates";
pub const SHAPE: &str = "shape";
pub const CARET: &str = "caret";
pub const VIDEO: &str = "video";
pub const VIDEO_PLACE: &str = "video-place";
pub const VIDEO_GONE: &str = "video-gone";
pub const VIDEO_MASK: &str = "video-mask";
pub const CURSOR_AT: &str = "cursor-at";
pub const DRAW: &str = "draw";
/// Link side to page: several messages to apply before presenting.
pub const BATCH: &str = "batch";
pub const ANSWER: &str = "answer";
/// Link side to page: whether the computer takes a pen, once its second
/// word of features came (spec section 4.2.1).
pub const PEN_TAKEN: &str = "pen-taken";
/// Link side to page: whether the computer scrolls by a finger's distance
/// (`caps::more::FINGER_SCROLL`, spec section 5.13).
pub const FINGER_SCROLL: &str = "finger-scroll";
pub const WINDOW_LIST: &str = "window-list";
/// Link side to page: the computer lists its windows only once its user
/// logs in again (`caps::more::WINDOWS_AFTER_LOGIN`, spec section 5.21).
pub const WINDOWS_AFTER_LOGIN: &str = "windows-after-login";
pub const SCREEN_OPTIONS: &str = "screen-options";
pub const TEXT_FOCUS: &str = "text-focus";
pub const FAILED_SESSIONS: &str = "failed-sessions";

/// Sends a message to the other side, handing over the buffer given, or
/// each of the buffers of an array given, if the other side runs in another
/// thread.
pub type Post = Rc<dyn Fn(JsValue, Option<&JsValue>)>;

pub fn message(tag: &str, args: &[JsValue]) -> JsValue {
    let array = Array::new();
    array.push(&tag.into());
    for arg in args {
        array.push(arg);
    }
    array.into()
}

/// The tag and arguments of a message.
pub fn split(message: &JsValue) -> Option<(String, Array)> {
    let array = message.dyn_ref::<Array>()?;
    let tag = array.get(0).as_string()?;
    Some((tag, array.slice(1, array.length())))
}

/// The browser's clock, in milliseconds.
pub fn now() -> f64 {
    performance().map_or(0.0, |p| p.now())
}

/// The time, in milliseconds since 1970, as the page and its worker both
/// tell it: what the page's start is given in ([`crate::startup`]).
pub fn epoch() -> f64 {
    performance().map_or_else(js_sys::Date::now, |p| p.time_origin() + p.now())
}

fn performance() -> Option<web_sys::Performance> {
    let global = js_sys::global();
    if let Some(w) = global.dyn_ref::<Window>() {
        w.performance()
    } else if let Some(w) = global.dyn_ref::<WorkerGlobalScope>() {
        w.performance()
    } else {
        None
    }
}

pub fn set_timeout(callback: &js_sys::Function, ms: i32) {
    let global = js_sys::global();
    if let Some(w) = global.dyn_ref::<Window>() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(callback, ms);
    } else if let Some(w) = global.dyn_ref::<WorkerGlobalScope>() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(callback, ms);
    }
}

/// Closes a decoded `VideoFrame` no one shows, freeing the decoder's buffer.
pub(crate) fn close_frame(frame: &JsValue) {
    if let Ok(close) = js_sys::Reflect::get(frame, &"close".into()) {
        if let Some(close) = close.dyn_ref::<js_sys::Function>() {
            let _ = close.call0(frame);
        }
    }
}

/// Whether the browser says it is online (`navigator.onLine`), in a page or
/// in a worker; `None` where it does not say.
pub fn online() -> Option<bool> {
    let navigator = js_sys::Reflect::get(&js_sys::global(), &"navigator".into()).ok()?;
    js_sys::Reflect::get(&navigator, &"onLine".into())
        .ok()?
        .as_bool()
}

/// Runs `f` soon, after the current event: the page and the link side in the
/// page then call each other as a worker and the page would, never while
/// the other is busy.
pub fn soon(f: impl FnOnce() + 'static) {
    let callback: js_sys::Function = Closure::once_into_js(f).unchecked_into();
    let global = js_sys::global();
    if let Some(w) = global.dyn_ref::<Window>() {
        w.queue_microtask(&callback);
    } else if let Some(w) = global.dyn_ref::<WorkerGlobalScope>() {
        w.queue_microtask(&callback);
    }
}

/// Schedules `f` before the browser's next repaint on the window.
pub fn animation_frame(f: impl FnOnce() + 'static) {
    let callback: js_sys::Function = Closure::once_into_js(f).unchecked_into();
    if let Some(w) = js_sys::global().dyn_ref::<Window>() {
        let _ = w.request_animation_frame(&callback);
    }
}
