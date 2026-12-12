// SPDX-License-Identifier: AGPL-3.0-only
//! The page's side of the corner menu (`www/menu.js`): what the menu asks
//! of the page, and what the page tells the menu.
//!
//! The page tells the menu with events on the window, whose `detail` is an
//! object:
//! - `vitral-link` { connected, input, name, via }: a session started, or
//!   (`connected` false) the link closed; `name` is the computer's, as it
//!   introduced itself in the handshake, and `via` how the link goes
//!   ("usb", "network", or "" when the page does not know).
//! - `vitral-keyboard` { offered, open }: whether the device's keyboard is
//!   offered (a touch screen, and a computer that takes input) and open.
//!
//! The menu's listeners only show what they hear: they never call back into
//! the page while it tells them. The menu asks with the functions below,
//! from its own events (a tap).

use std::cell::Cell;

use js_sys::{Object, Reflect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{CustomEvent, CustomEventInit, Event, Window};

use super::{running, via, Page};
use crate::auto_keyboard::Act;
use crate::bridge;

/// The event that says how the link is.
const LINK: &str = "vitral-link";
/// The event that says how the device's keyboard is.
const KEYBOARD: &str = "vitral-keyboard";
/// The most keys a shortcut presses at once.
const MOST_KEYS: usize = 4;

thread_local! {
    /// Whether a tap on the picture makes the page full screen; the user
    /// who leaves full screen from the menu keeps the browser's bars.
    static AUTO_FULLSCREEN: Cell<bool> = const { Cell::new(true) };
    /// Whether the page opens the device's keyboard by itself when a touch
    /// on this device's screen focuses a text field on the computer
    /// ([`crate::auto_keyboard`]); the corner menu's switch, on at first.
    static AUTO_KEYBOARD: Cell<bool> = const { Cell::new(true) };
}

/// Tells the menu: an event `name` on `window`, its detail made of
/// `fields`.
pub(super) fn tell(window: &Window, name: &str, fields: &[(&str, JsValue)]) {
    let detail = Object::new();
    for (key, value) in fields {
        let _ = Reflect::set(&detail, &(*key).into(), value);
    }
    let init = CustomEventInit::new();
    init.set_detail(&detail);
    if let Ok(event) = CustomEvent::new_with_event_init_dict(name, &init) {
        let _ = window.dispatch_event(&event);
    }
}

/// True if `event` happened over the page's own controls (an element
/// marked `data-own`, as the corner menu): what is done there stays on the
/// page, and does not go to the computer.
pub(super) fn over_own(event: &Event) -> bool {
    event
        .target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        .and_then(|e| e.closest("[data-own]").ok().flatten())
        .is_some()
}

/// True while a tap on the picture makes the page full screen.
pub(super) fn auto_fullscreen() -> bool {
    AUTO_FULLSCREEN.with(Cell::get)
}

/// Runs `f` on the running page, unless there is none or it is busy.
fn with_page(f: impl FnOnce(&mut Page)) {
    if let Some(page) = running() {
        if let Ok(mut p) = page.try_borrow_mut() {
            f(&mut p);
        }
    }
}

/// Opens or closes the device's keyboard: called in a tap's events, where
/// the browser shows its keyboard for the field focused.
#[wasm_bindgen(js_name = toggleKeyboard)]
pub fn toggle_keyboard() {
    with_page(Page::toggle_keyboard);
}

/// Presses `keys`, Linux key codes, one after the other, then lets them go
/// in the reverse order: a shortcut (Ctrl, Tab; Ctrl, C) or a single key
/// (Esc, an arrow), through the page's input to the computer, while it
/// takes input. At most [`MOST_KEYS`]. The menu calls it from its keys,
/// which leave the device's keyboard open.
#[wasm_bindgen(js_name = pressKeys)]
pub fn press_keys(keys: Vec<u32>) {
    with_page(|p| p.press_keys(&keys));
}

/// Closes the link, until the user connects again from the overlay
/// ([`bridge::HANG_UP`]).
#[wasm_bindgen(js_name = hangUp)]
pub fn hang_up() {
    with_page(|p| {
        p.close_keyboard();
        p.post_link(bridge::message(bridge::HANG_UP, &[]));
    });
}

/// Whether a tap on the picture makes the page full screen: false once the
/// user left full screen from the menu, true once they asked for it again.
#[wasm_bindgen(js_name = autoFullscreen)]
pub fn set_auto_fullscreen(on: bool) {
    AUTO_FULLSCREEN.with(|a| a.set(on));
}

/// Whether the page opens the device's keyboard by itself when a touch on
/// this device's screen (a finger, a pen) focuses a text field on the
/// computer: the corner menu's "Automatic keyboard" switch, which keeps the
/// choice in the browser's storage and says it here as the menu starts.
/// Off, the keyboard opens only when the user asks for it.
#[wasm_bindgen(js_name = setAutoKeyboard)]
pub fn set_auto_keyboard(on: bool) {
    AUTO_KEYBOARD.with(|a| a.set(on));
}

/// Hook for the computer's word that a text field has focus, or lost it,
/// as [`bridge::TEXT_FOCUS`] brings it: may open or close the device's
/// keyboard ([`Page::text_field_focused`]). Tests call it directly.
#[wasm_bindgen(js_name = textFieldFocused)]
pub fn text_field_focused(focused: bool) {
    with_page(|p| p.text_field_focused(focused));
}

impl Page {
    /// Tells the menu how the link is: `via` as [`bridge::CONNECTED`] says
    /// it, absent when the link closed.
    pub(super) fn tell_link(&self, via: Option<String>) {
        let connected = via.is_some();
        let via = match via.as_deref() {
            Some("") => via::served_through(),
            other => other.unwrap_or_default().to_owned(),
        };
        tell(
            &self.window,
            LINK,
            &[
                ("connected", connected.into()),
                ("input", self.input_enabled.into()),
                ("name", self.computer.as_str().into()),
                ("via", via.into()),
            ],
        );
    }

    /// Tells the menu whether the device's keyboard is offered, and `open`.
    pub(super) fn tell_keyboard(&self, open: bool) {
        let offered = self.keyboard_offered();
        tell(
            &self.window,
            KEYBOARD,
            &[
                ("offered", offered.into()),
                ("open", (open && offered).into()),
            ],
        );
    }

    fn press_keys(&mut self, keys: &[u32]) {
        if !self.input_enabled || keys.is_empty() || keys.len() > MOST_KEYS {
            return;
        }
        self.send(&crate::typing::presses(keys));
    }

    /// Hook: the computer says a text field on this device's screen has
    /// focus (`focused`), or that none has. Where the keyboard is offered,
    /// it opens only for a focus a touch on this device asked for, and
    /// closes only if the page opened it ([`crate::auto_keyboard`]). A
    /// browser shows its keyboard for a field focused soon after a tap, as
    /// the tap that focused the computer's field.
    pub(super) fn text_field_focused(&mut self, focused: bool) {
        if !self.keyboard_offered() {
            return;
        }
        let on = AUTO_KEYBOARD.with(Cell::get);
        let now = js_sys::Date::now();
        match self.keyboard.auto.focus(focused, self.typing(), on, now) {
            Act::Open => self.toggle_keyboard(),
            Act::Close => self.close_keyboard(),
            Act::Keep => {}
        }
    }

    /// Three fingers tapped the picture: the device's keyboard opens or
    /// closes.
    pub(super) fn three_fingers_tapped(&mut self) {
        if self.keyboard_offered() {
            self.toggle_keyboard();
        }
    }
}
