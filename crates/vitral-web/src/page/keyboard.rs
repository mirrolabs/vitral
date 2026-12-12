// SPDX-License-Identifier: AGPL-3.0-only
//! A phone's or a tablet's keyboard for the computer: on a touch screen,
//! the corner menu ([`super::menu`]: a long press on its button, a pin, a
//! tile) or three fingers that tap the picture open the device's own
//! keyboard, over a hidden field. The keys it lacks (Esc, Tab, the arrows,
//! Copy, Paste...) are in the corner menu, which opens over the keyboard
//! and leaves it open ([`super::menu::press_keys`]).
//! What is typed reaches the computer as text, which it types whatever its
//! keyboard layout (`caps::TEXT`), or as the keys of a US keyboard where it
//! takes keys only ([`crate::typing`]). The corner menu sits above the
//! device's keyboard ([`super::device_keyboard`]).
//!
//! The device's keyboard comes over the page, which keeps its size, and
//! covers half the picture: while typing, the picture is enlarged, above
//! the keyboard, about where a finger last touched, the field being written in,
//! to about one pixel of the computer for a pixel of the page
//! ([`crate::view::typing`]), unless two fingers chose a view
//! ([`super::zoom`]).

use vitral_proto::Message;
use wasm_bindgen::JsValue;
use web_sys::{Document, Event, HtmlInputElement, InputEvent};

use super::{element, input::listen, Page, Shared};
use crate::auto_keyboard::AutoKeyboard;
use crate::typing::{self, keys, SENTINEL};

/// Above this height, in CSS pixels, the device's keyboard is open.
const KEYBOARD_OPEN: f64 = 100.0;

pub(super) struct Keyboard {
    field: HtmlInputElement,
    /// The computer types text as it is.
    pub(super) text: bool,
    /// What the field held at its last change.
    held: String,
    /// Where a finger last touched the picture, in output pixels: where the
    /// picture is enlarged while typing.
    pub(super) touched: Option<(i32, i32)>,
    /// The middle of the text cursor, where the computer says it is: where
    /// the picture is enlarged while typing, rather than the last touch.
    pub(super) caret: Option<(i32, i32)>,
    /// The device's keyboard was seen open while typing.
    opened: bool,
    /// The last touch on this device's screen, and whether the page opened
    /// the keyboard itself for the computer's text focus.
    pub(super) auto: AutoKeyboard,
}

impl Keyboard {
    pub(super) fn new(document: &Document) -> Result<Self, JsValue> {
        let field: HtmlInputElement = element(document, "typing")?;
        field.set_value(SENTINEL);
        Ok(Self {
            field,
            text: false,
            held: SENTINEL.to_owned(),
            touched: None,
            caret: None,
            opened: false,
            auto: AutoKeyboard::default(),
        })
    }
}

/// Listens to the keyboard's field.
pub(super) fn attach(page: &Shared) -> Result<(), JsValue> {
    let field = web_sys::EventTarget::from(page.borrow().keyboard.field.clone());
    listen(&field, "input", page, Page::on_typed)?;
    listen(&field, "focus", page, |p, _: Event| p.show_typing(true))?;
    listen(&field, "blur", page, |p, _: Event| p.show_typing(false))?;
    Ok(())
}

impl Page {
    /// Offers the keyboard on a touch screen, while the computer takes
    /// input: the corner menu shows its controls then ([`super::menu`]).
    pub(super) fn apply_keyboard(&mut self) {
        if self.keyboard_offered() {
            self.tell_keyboard(self.typing());
        } else {
            let _ = self.keyboard.field.blur();
            self.show_typing(false);
        }
    }

    /// True on a touch screen, while the computer takes input.
    pub(super) fn keyboard_offered(&self) -> bool {
        self.input_enabled && !self.mouse
    }

    pub(super) fn typing(&self) -> bool {
        let field: &web_sys::Element = self.keyboard.field.as_ref();
        self.document.active_element().as_ref() == Some(field)
    }

    /// Opens or closes the device's keyboard. The field's own focus and
    /// blur reach a page that is busy here, so the page follows from here;
    /// they move it when the device closes its keyboard by itself. A
    /// browser shows its keyboard for a field focused in a tap's events,
    /// or soon after a tap.
    pub(super) fn toggle_keyboard(&mut self) {
        if self.typing() {
            self.close_keyboard();
        } else {
            self.keyboard.field.set_value(SENTINEL);
            self.keyboard.held = SENTINEL.to_owned();
            let _ = self.keyboard.field.focus();
            self.show_typing(true);
        }
    }

    /// Notes a finger or a pen that touches or leaves the picture now: a
    /// text field focused soon after asks for the device's keyboard
    /// ([`crate::auto_keyboard`]). A mouse never does, the device's own
    /// included.
    pub(super) fn touched_here(&mut self, event: &web_sys::PointerEvent) {
        let now = js_sys::Date::now();
        self.keyboard.auto.pointer(&event.pointer_type(), now);
    }

    /// Closes the device's keyboard.
    pub(super) fn close_keyboard(&mut self) {
        let _ = self.keyboard.field.blur();
        self.show_typing(false);
    }

    /// Follows the device's keyboard as the visible part of the page
    /// changes. Closed by the device itself (a back gesture, its own
    /// button), the keyboard may leave the field focused on some phones:
    /// the field lets go of the focus with the keyboard.
    pub(super) fn follow_device_keyboard(&mut self) {
        if !self.typing() {
            self.keyboard.opened = false;
            return;
        }
        if self.keyboard_cover() > KEYBOARD_OPEN {
            self.keyboard.opened = true;
        } else if std::mem::take(&mut self.keyboard.opened) {
            self.close_keyboard();
        }
    }

    /// The page while typing (`shown`) or not: the body's class lifts the
    /// corner menu above the device's keyboard (`www/menu.css`), and the
    /// view follows what still shows of the picture.
    fn show_typing(&mut self, shown: bool) {
        self.place_over_keyboard();
        if !shown {
            self.keyboard.opened = false;
            self.keyboard.auto.closed();
        }
        if let Some(body) = self.document.body() {
            body.set_class_name(if shown { "typing" } else { "" });
        }
        self.refresh_view();
        self.tell_keyboard(shown);
    }

    /// Presses and lets go of `key`, with Shift if `shift`.
    pub(super) fn tap_key(&mut self, key: u32, shift: bool) {
        let msgs = if shift {
            typing::presses(&[keys::SHIFT, key])
        } else {
            typing::presses(&[key])
        };
        if self.input_enabled {
            self.send(&msgs);
        }
    }

    fn on_typed(&mut self, e: InputEvent) {
        let value = self.keyboard.field.value();
        let (erased, typed) = typing::change(&self.keyboard.held, &value);
        for _ in 0..erased {
            self.tap_key(keys::BACKSPACE, false);
        }
        self.type_text(&typed);
        // While a word is being composed the field is left alone, unless
        // the characters of its own went.
        let again =
            !value.starts_with(SENTINEL) || (!e.is_composing() && typing::starts_again(&value));
        if again {
            self.keyboard.field.set_value(SENTINEL);
            self.keyboard.held = SENTINEL.to_owned();
        } else {
            self.keyboard.held = value;
        }
    }

    /// Types `text`: as text where the computer takes it; otherwise
    /// character by character, as keys.
    fn type_text(&mut self, text: &str) {
        if text.is_empty() || !self.input_enabled {
            return;
        }
        if self.keyboard.text {
            let msgs: Vec<Message> = typing::pieces(text)
                .into_iter()
                .map(|text| Message::Text { text })
                .collect();
            self.send(&msgs);
            return;
        }
        for (key, shift) in text.chars().filter_map(typing::key_of) {
            self.tap_key(key, shift);
        }
    }
}
