// SPDX-License-Identifier: AGPL-3.0-only
//! The page's glue between the window list and the device's screen (spec
//! section 5.21) and the corner menu: what the link side posts goes to the
//! menu's hooks, and what the user chooses there goes to the computer.
//!
//! From the computer, to the hooks on `self.vitralMenu` (`www/menu.js`),
//! each called only if it exists:
//! - [`bridge::WINDOW_LIST`]: `setWindowsAvailable(true)`, then
//!   `setWindowList(windows, screens)`, `windows` as
//!   `[{ id, title, screen, app, minimized }]` (`screen` the id of its
//!   screen, or null), `screens` as `[{ id, name, here, primary, own }]`,
//!   ids being indices in the computer's list; and on a new link
//!   `setWindowsAvailable(false)` until a list comes.
//! - [`bridge::WINDOWS_AFTER_LOGIN`]: `setWindowsAfterLogin(true)`: the
//!   computer lists its windows only once its user logs in again, which the
//!   menu says in place of the list.
//! - [`bridge::SCREEN_OPTIONS`]: `setScreenOptions({ mode: 'extend' |
//!   'mirror', mirrorOf, scale: 'auto' | percent, primary, screens: [{ index,
//!   name, primary, isThisDevice }], width, height, canScale, canPrimary })`,
//!   `width` and `height` the size of the picture shown (the mirrored
//!   screen's, mirroring); `setScreenOptions(null)` on a new link.
//! - [`bridge::TEXT_FOCUS`]: the page opens or closes the device's keyboard
//!   ([`Page::text_field_focused`]).
//!
//! To the computer, once it sent a list on this link (it then takes the
//! requests), or, where its windows come after a login, only the wish for
//! the list (`onWindowsAsked`, `requestWindows()`, spec section 5.21): the
//! handlers registered with the menu's `onWindowsAsked`, `onMoveWindow`,
//! `onScreenModeRequest`, `onScaleRequest` and `onPrimaryRequest`, and the
//! module's exports, which do the same: `requestWindows()`,
//! `bringWindow(id)`, `moveWindow(id, screen)`, `requestScreenMode('extend'
//! | 'mirror', index)`, `requestScale(percent | 'auto')`,
//! `requestPrimary(bool)`. A value the protocol does not take is dropped
//! here, not sent.

use std::cell::Cell;

use js_sys::{Array, Function, Reflect};
use vitral_proto::{
    screen_request, valid_screen_request, window_request, Message, MAX_LISTED_SCREENS,
};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use super::{running, Page};
use crate::bridge;

thread_local! {
    /// Whether the computer sent a list on this link, and the index of the
    /// screen this device shows in it.
    static TAKEN: Cell<(bool, Option<u32>)> = const { Cell::new((false, None)) };
    /// Whether the computer lists its windows only once its user logs in
    /// again: it then takes only the wish for the list.
    static AFTER_LOGIN: Cell<bool> = const { Cell::new(false) };
}

/// True for the tags this module handles.
pub(super) fn from_link(tag: &str) -> bool {
    matches!(
        tag,
        bridge::WINDOW_LIST
            | bridge::WINDOWS_AFTER_LOGIN
            | bridge::SCREEN_OPTIONS
            | bridge::TEXT_FOCUS
    )
}

/// Calls the menu's hook `name` with `args`, if the menu has it.
fn hook(name: &str, args: &[JsValue]) {
    let menu = Reflect::get(&js_sys::global(), &"vitralMenu".into()).unwrap_or(JsValue::NULL);
    if menu.is_object() {
        if let Ok(f) = Reflect::get(&menu, &name.into()).and_then(|f| f.dyn_into::<Function>()) {
            let _ = f.apply(&menu, &args.iter().collect::<Array>());
        }
    }
}

impl Page {
    /// Acts on a message of [`from_link`].
    pub(super) fn on_windows(&mut self, tag: &str, args: &Array) {
        match tag {
            bridge::WINDOW_LIST => {
                let here = args.get(2).as_f64().map(|h| h as u32);
                TAKEN.with(|t| t.set((true, here)));
                hook("setWindowsAvailable", &[true.into()]);
                hook("setWindowList", &[args.get(0), args.get(1)]);
            }
            bridge::WINDOWS_AFTER_LOGIN => {
                AFTER_LOGIN.with(|a| a.set(true));
                hook("setWindowsAfterLogin", &[true.into()]);
            }
            bridge::SCREEN_OPTIONS => hook("setScreenOptions", &[args.get(0)]),
            _ => self.text_field_focused(args.get(0).as_bool().unwrap_or(false)),
        }
    }

    /// A new link: nothing is offered until the computer sends a list; the
    /// menu's choices come here.
    pub(super) fn windows_reset(&mut self) {
        TAKEN.with(|t| t.set((false, None)));
        AFTER_LOGIN.with(|a| a.set(false));
        hook("setWindowsAvailable", &[false.into()]);
        hook("setScreenOptions", &[JsValue::NULL]);
        let handlers: [(&str, JsValue); 5] = [
            (
                "onWindowsAsked",
                Closure::<dyn Fn()>::new(request_windows).into_js_value(),
            ),
            (
                "onMoveWindow",
                Closure::<dyn Fn(f64, JsValue)>::new(|id: f64, screen: JsValue| {
                    match screen.as_f64() {
                        Some(s) => move_window(id, s),
                        None => bring_window(id),
                    }
                })
                .into_js_value(),
            ),
            (
                "onScreenModeRequest",
                Closure::<dyn Fn(String, JsValue)>::new(|mode: String, index: JsValue| {
                    request_screen_mode(&mode, index)
                })
                .into_js_value(),
            ),
            (
                "onScaleRequest",
                Closure::<dyn Fn(JsValue)>::new(request_scale).into_js_value(),
            ),
            (
                "onPrimaryRequest",
                Closure::<dyn Fn(bool)>::new(request_primary).into_js_value(),
            ),
        ];
        for (name, handler) in handlers {
            hook(name, &[handler]);
        }
    }
}

/// Sends `msg` to the computer, if it takes the window list on this link,
/// or if it is the wish for the list where the list comes after a login.
/// A page busy at that moment sends it once it is free. What the menu asks
/// of this device's screen, and why a request was not sent, also goes to
/// the computer's log ([`asked`]).
fn ask(msg: Message) {
    deliver(msg, true);
}

/// [`ask`], once more a moment later if `again` and the page is busy.
fn deliver(msg: Message, again: bool) {
    let wish = matches!(
        msg,
        Message::WindowRequest {
            action: window_request::LIST,
            ..
        }
    );
    if !TAKEN.with(Cell::get).0 && !(wish && AFTER_LOGIN.with(Cell::get)) {
        let not_sent = format!(
            "{}: not sent, the computer has not listed its screens on this link",
            asked(&msg)
        );
        note(&msg, not_sent);
        return;
    }
    let Some(page) = running() else {
        return;
    };
    let Ok(mut p) = page.try_borrow_mut() else {
        match again {
            true => bridge::soon(move || deliver(msg, false)),
            false => note(
                &msg,
                format!("{}: not sent, the page was busy", asked(&msg)),
            ),
        }
        return;
    };
    // Said first: the request may end the link, as when the device goes to
    // another screen.
    if matches!(msg, Message::ScreenRequest { .. }) {
        p.post_link(bridge::message(bridge::NOTE, &[asked(&msg).into()]));
    }
    p.send(&[msg]);
}

/// Says `text` of a request `msg` not sent in the computer's log, through
/// the link side's notes, where it is a screen request.
fn note(msg: &Message, text: String) {
    if !matches!(msg, Message::ScreenRequest { .. }) {
        return;
    }
    if let Some(page) = running() {
        if let Ok(mut p) = page.try_borrow_mut() {
            p.post_link(bridge::message(bridge::NOTE, &[text.into()]));
        }
    }
}

/// What `msg` asks, as the log says it: "vitral: the menu asks to mirror
/// screen 0".
fn asked(msg: &Message) -> String {
    let what = match *msg {
        Message::ScreenRequest { action, value } => match action {
            screen_request::EXTEND => "to extend the desktop".to_owned(),
            screen_request::MIRROR => format!("to mirror screen {value}"),
            screen_request::SCALE => format!("for a scale of {value}"),
            _ => format!("for the main display: {value}"),
        },
        Message::WindowRequest { action, id, .. } => format!("window request {action} for {id}"),
        _ => String::new(),
    };
    format!("vitral: the menu asks {what}")
}

/// An identifier or index from the page, if it is one.
fn whole(value: f64, below: f64) -> Option<u32> {
    (value.fract() == 0.0 && (0.0..below).contains(&value)).then_some(value as u32)
}

/// Asks the computer for its windows now.
#[wasm_bindgen(js_name = requestWindows)]
pub fn request_windows() {
    let (action, id, screen) = (window_request::LIST, 0, 0);
    ask(Message::WindowRequest { action, id, screen });
}

/// Brings window `id` of the last list to this device's screen.
#[wasm_bindgen(js_name = bringWindow)]
pub fn bring_window(id: f64) {
    if let Some(id) = whole(id, 4_294_967_296.0) {
        let (action, screen) = (window_request::BRING, 0);
        ask(Message::WindowRequest { action, id, screen });
    }
}

/// Moves window `id` of the last list to screen `screen` of it; to this
/// device's screen, it is brought here.
#[wasm_bindgen(js_name = moveWindow)]
pub fn move_window(id: f64, screen: f64) {
    let Some(screen) = whole(screen, MAX_LISTED_SCREENS as f64) else {
        return;
    };
    if TAKEN.with(Cell::get).1 == Some(screen) {
        return bring_window(id);
    }
    if let Some(id) = whole(id, 4_294_967_296.0) {
        let (action, screen) = (window_request::MOVE, screen as u8);
        ask(Message::WindowRequest { action, id, screen });
    }
}

/// Asks to extend the desktop onto this device's own screen (`'extend'`),
/// or to mirror screen `index` of the last list (`'mirror'`).
#[wasm_bindgen(js_name = requestScreenMode)]
pub fn request_screen_mode(mode: &str, index: JsValue) {
    let request = match mode {
        "extend" => (screen_request::EXTEND, Some(0)),
        "mirror" => (
            screen_request::MIRROR,
            index
                .as_f64()
                .and_then(|i| whole(i, MAX_LISTED_SCREENS as f64)),
        ),
        _ => return,
    };
    screen(request.0, request.1);
}

/// Asks for this device's screen's scale: a percent of 100, 125, 150, 175
/// or 200, or `'auto'` for the computer's choice for its kind.
#[wasm_bindgen(js_name = requestScale)]
pub fn request_scale(value: JsValue) {
    let value = match value.as_string().as_deref() {
        Some("auto") => Some(0),
        Some(_) => None,
        None => value.as_f64().and_then(|v| whole(v, 65_536.0)),
    };
    screen(screen_request::SCALE, value);
}

/// Asks for this device's screen to be the computer's main display, or no
/// longer.
#[wasm_bindgen(js_name = requestPrimary)]
pub fn request_primary(on: bool) {
    screen(screen_request::PRIMARY, Some(u32::from(on)));
}

/// Sends a `ScreenRequest` of `action` for `value`, where it may travel.
fn screen(action: u8, value: Option<u32>) {
    let Some(value) = value.and_then(|v| u16::try_from(v).ok()) else {
        return;
    };
    if valid_screen_request(action, value) {
        ask(Message::ScreenRequest { action, value });
    }
}
