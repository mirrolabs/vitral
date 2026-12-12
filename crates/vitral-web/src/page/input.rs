// SPDX-License-Identifier: AGPL-3.0-only
//! Pointer, wheel and keyboard: what the user does goes to the link side, as
//! messages for the sender.

use std::rc::Rc;

use vitral_proto::{touch, Message};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{KeyboardEvent, PointerEvent, WheelEvent};

use super::{Page, Shared};
use crate::convert;
use crate::pen::Happened;

/// How far over the bars, in CSS pixels, a finger still reaches the
/// picture's edge: about the half of a fingertip.
pub(super) const FINGER_REACH: f64 = 32.0;

impl Page {
    /// Notes whether the user points with a mouse, which shows a pointer of
    /// the page's own, or by touch or with a pen, which do not.
    pub(super) fn pointer_kind(&mut self, event: &PointerEvent) {
        let mouse = event.pointer_type() == "mouse";
        if mouse != self.mouse {
            self.mouse = mouse;
            self.apply_cursor();
            self.apply_keyboard();
        }
    }

    /// Position of a pointer event in output pixels, if over the picture;
    /// a finger or a pen also near it, over the bars, reaching its edge
    /// ([`FINGER_REACH`]).
    pub(super) fn position(&self, event: &PointerEvent) -> Option<(i32, i32)> {
        let rect = self.canvas.get_bounding_client_rect();
        let reach = if event.pointer_type() == "mouse" {
            0.0
        } else {
            FINGER_REACH
        };
        convert::to_output_within(
            (
                f64::from(event.client_x()) - rect.left(),
                f64::from(event.client_y()) - rect.top(),
            ),
            (rect.width(), rect.height()),
            self.size,
            reach,
        )
    }
}

pub(super) fn listen<E: JsCast + wasm_bindgen::convert::FromWasmAbi + 'static>(
    target: &web_sys::EventTarget,
    name: &str,
    page: &Shared,
    handler: fn(&mut Page, E),
) -> Result<(), JsValue> {
    let page = Rc::clone(page);
    let closure = Closure::<dyn FnMut(E)>::new(move |event: E| {
        if let Ok(mut p) = page.try_borrow_mut() {
            handler(&mut p, event);
        }
    });
    let options = web_sys::AddEventListenerOptions::new();
    options.set_passive(false);
    target.add_event_listener_with_callback_and_add_event_listener_options(
        name,
        closure.as_ref().unchecked_ref(),
        &options,
    )?;
    closure.forget();
    Ok(())
}

/// Listens to what the user does on the page.
pub(super) fn attach(page: &Shared) -> Result<(), JsValue> {
    let (canvas, window): (web_sys::EventTarget, web_sys::EventTarget) = {
        let p = page.borrow();
        (p.canvas.clone().into(), p.window.clone().into())
    };
    listen(&canvas, "pointermove", page, Page::on_pointer_move)?;
    listen(&canvas, "pointerdown", page, Page::on_pointer_down)?;
    listen(&canvas, "pointerup", page, Page::on_pointer_up)?;
    listen(&canvas, "pointercancel", page, Page::on_pointer_cancel)?;
    listen(&canvas, "pointerenter", page, |p, _: PointerEvent| {
        p.over = true;
        p.apply_cursor();
    })?;
    listen(&canvas, "pointerleave", page, |p, _: PointerEvent| {
        p.over = false;
        p.apply_cursor();
    })?;
    listen(&canvas, "contextmenu", page, |_, e: web_sys::MouseEvent| {
        e.prevent_default()
    })?;
    // Listen on `window` so Smart TV remote wheels and edge gestures still
    // scroll the remote desktop instead of leaking to the TV browser chrome.
    listen(&window, "wheel", page, Page::on_wheel)?;
    listen(&window, "keydown", page, Page::on_key_down)?;
    listen(&window, "keyup", page, Page::on_key_up)?;
    listen(&window, "focus", page, |p, _: web_sys::Event| {
        p.apply_cursor()
    })?;
    // The cursor picture follows the size the canvas is shown at.
    listen(&window, "resize", page, |p, _: web_sys::Event| {
        p.apply_cursor();
        p.refresh_view();
    })?;
    // The device's keyboard comes over the page: the corner menu goes
    // above it, and the view follows what still shows (device_keyboard).
    listen(&window, "blur", page, Page::on_blur)?;
    super::pen::attach(page)?;
    super::fit::attach(page)?;
    super::wake::attach(page)?;
    // A browser may take the GPU away, as when a tablet sleeps. Asking to get
    // it back, then starting again, redraws everything; the page reconnects.
    listen(&canvas, "webglcontextlost", page, |_, e: web_sys::Event| {
        e.prevent_default()
    })?;
    listen(
        &canvas,
        "webglcontextrestored",
        page,
        |p, _: web_sys::Event| {
            let _ = p.window.location().reload();
        },
    )?;
    Ok(())
}

impl Page {
    /// True while the user's input goes to the sender: a page in the
    /// background must not drive the pointer. When it runs on the sending
    /// computer itself, the real mouse would pass over it and be pulled
    /// back; a press focuses the page and sends the position.
    fn drives(&self) -> bool {
        self.input_enabled && self.document.has_focus().unwrap_or(false)
    }

    fn on_pointer_move(&mut self, e: PointerEvent) {
        self.pointer_kind(&e);
        if self.pen(&e, Happened::Moved) {
            return;
        }
        if e.pointer_type() == "mouse" && !self.over {
            self.over = true;
            self.apply_cursor();
        }
        if self.zoom_finger(&e, touch::MOVE) || self.finger(&e, touch::MOVE) {
            return;
        }
        let at = self.position(&e);
        if e.pointer_type() == "touch" {
            if let Some(at) = at {
                let now = js_sys::Date::now();
                let acts = self.touch.moved(e.pointer_id(), at, page_point(&e), now);
                self.act(&acts);
            }
            return;
        }
        if self.drives() {
            if let (Some((x, y)), Some(output)) = (at, self.output) {
                if self.pointer != Some((x, y)) {
                    self.send(&[Message::PointerMotion { output, x, y }]);
                }
            }
        }
        self.pointer = at;
    }

    fn on_pointer_down(&mut self, e: PointerEvent) {
        e.prevent_default();
        self.pointer_kind(&e);
        if !self.input_enabled {
            return;
        }
        self.touched_here(&e);
        // A finger keeps the device's keyboard open: it may tap another
        // field to write in, or three fingers close the keyboard.
        if !(e.pointer_type() == "touch" && self.typing()) {
            let _ = self.canvas.focus();
        }
        if self.pen(&e, Happened::Down) {
            return;
        }
        if e.pointer_type() == "mouse" {
            self.over = true;
        }
        self.apply_cursor();
        if e.pointer_type() == "touch" {
            if e.is_primary() {
                self.clear_stale_primary_touch(e.pointer_id());
            }
            let _ = self.canvas.set_pointer_capture(e.pointer_id());
        }
        if self.zoom_finger(&e, touch::DOWN) {
            return;
        }
        if e.pointer_type() != "mouse" {
            // Where the picture is enlarged while typing.
            self.keyboard.touched = self.position(&e).or(self.keyboard.touched);
        }
        if self.finger(&e, touch::DOWN) {
            return;
        }
        let at = self.position(&e);
        if e.pointer_type() == "touch" {
            if let Some(at) = at {
                // A finger that touches stops a fling, as on a phone.
                self.stop_fling();
                let now = js_sys::Date::now();
                let acts = self.touch.down(e.pointer_id(), at, page_point(&e), now);
                self.act(&acts);
            }
            return;
        }
        let (Some((x, y)), Some(output), Some(button)) =
            (at, self.output, convert::button(e.button()))
        else {
            return;
        };
        let _ = self.canvas.set_pointer_capture(e.pointer_id());
        self.pointer = at;
        self.buttons.insert(button);
        self.send(&[
            Message::PointerMotion { output, x, y },
            Message::PointerButton {
                button,
                pressed: true,
            },
        ]);
    }

    fn on_pointer_up(&mut self, e: PointerEvent) {
        e.prevent_default();
        if self.input_enabled {
            self.touched_here(&e);
        }
        if e.pointer_type() != "mouse" {
            self.fill_screen();
        }
        if self.output.is_some() {
            self.awake.keep(&self.window);
        }
        if self.pen(&e, Happened::Up) {
            return;
        }
        if self.zoom_finger(&e, touch::UP) {
            return;
        }
        if self.finger(&e, touch::UP) {
            return;
        }
        if e.pointer_type() == "touch" {
            let acts = self.touch.up(e.pointer_id(), js_sys::Date::now());
            self.act(&acts);
            return;
        }
        let Some(button) = convert::button(e.button()) else {
            return;
        };
        if self.buttons.remove(&button) {
            self.send(&[Message::PointerButton {
                button,
                pressed: false,
            }]);
        }
    }

    /// The browser took a pointer away, as when a gesture of the system
    /// starts: a touch's drag ends.
    fn on_pointer_cancel(&mut self, e: PointerEvent) {
        if self.pen(&e, Happened::Gone) {
            return;
        }
        if self.zoom_finger(&e, touch::CANCEL) || self.finger(&e, touch::CANCEL) {
            return;
        }
        let acts = self.touch.cancel(e.pointer_id());
        self.act(&acts);
    }

    /// On a touch screen, the picture takes the whole screen, without the
    /// browser's bars: a phone turned sideways shows it as large as it can.
    /// A tap is the gesture browsers ask for before going full screen; the
    /// user leaves it as usual, or the system takes it away, and the next
    /// tap brings it back. If an Android/MIUI status bar stays stuck after
    /// pulling down notifications while fullscreen is still reported active,
    /// switching the fullscreen target between `<html>` and `<body>` prompts
    /// the browser to re-hide the system bar in the same user gesture.
    fn fill_screen(&self) {
        if !super::menu::auto_fullscreen() {
            return;
        }
        let target = match self.document.fullscreen_element() {
            None => self.document.document_element(),
            Some(current) if super::fit::should_resync_fullscreen(&self.window) => {
                let root = self.document.document_element();
                if root.as_ref() == Some(&current) {
                    self.document.body().map(Into::into).or(root)
                } else {
                    root
                }
            }
            Some(_) => return,
        };
        let Some(target) = target else {
            return;
        };
        let options = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&options, &"navigationUI".into(), &"hide".into());
        let request = js_sys::Reflect::get(&target, &"requestFullscreen".into());
        if let Ok(request) = request.and_then(|r| r.dyn_into::<js_sys::Function>()) {
            // A promise: refused where the browser does not allow it.
            if let Ok(promise) = request.call1(&target, &options) {
                if let Ok(promise) = promise.dyn_into::<js_sys::Promise>() {
                    let ignore = Closure::<dyn FnMut(JsValue)>::new(|_| {});
                    let _ = promise.catch(&ignore);
                    ignore.forget();
                }
            }
        }
    }

    fn on_wheel(&mut self, e: WheelEvent) {
        if !self.input_enabled || super::menu::over_own(&e) {
            return;
        }
        e.prevent_default();
        // Auto-focus on wheel so Smart TV remotes and unfocused windows scroll
        // immediately without needing an extra click first.
        if !self.document.has_focus().unwrap_or(false) {
            let _ = self.canvas.focus();
        }
        let mut msgs = Vec::with_capacity(2);
        if self.pointer.is_none() {
            let rect = self.canvas.get_bounding_client_rect();
            let at = convert::to_output_within(
                (
                    f64::from(e.client_x()) - rect.left(),
                    f64::from(e.client_y()) - rect.top(),
                ),
                (rect.width(), rect.height()),
                self.size,
                FINGER_REACH,
            );
            if let (Some((x, y)), Some(output)) = (at, self.output) {
                self.pointer = Some((x, y));
                msgs.push(Message::PointerMotion { output, x, y });
            }
        }
        let (horizontal, vertical) = convert::wheel_steps(e.delta_x(), e.delta_y(), e.delta_mode());
        if horizontal != 0 || vertical != 0 {
            msgs.push(Message::PointerAxis {
                horizontal,
                vertical,
            });
        }
        if !msgs.is_empty() {
            self.send(&msgs);
        }
    }

    fn on_key_down(&mut self, e: KeyboardEvent) {
        if !self.input_enabled || super::menu::over_own(&e) {
            return;
        }
        if let Some(vertical) = convert::tv_remote_scroll(&e.code(), &e.key(), e.key_code()) {
            e.prevent_default();
            let _ = self.canvas.focus();
            self.send(&[Message::PointerAxis {
                horizontal: 0,
                vertical,
            }]);
            return;
        }
        let Some(key) = convert::evdev(&e.code()) else {
            // Phone keyboards and Smart TV D-pad remotes often send empty or
            // `Unidentified` codes with meaning in `key`/`keyCode` only.
            if let Some(key) = convert::soft_key_evdev(&e.key(), e.key_code()) {
                e.prevent_default();
                // The device's keyboard stays open: Enter typed on it keeps
                // its field focused.
                if !self.typing() {
                    let _ = self.canvas.focus();
                }
                self.tap_key(key, false);
            }
            return;
        };
        // Keys go to the computer's applications, never escaping to a TV
        // browser's tab bar or spatial navigation.
        e.prevent_default();
        if !self.document.has_focus().unwrap_or(false) {
            let _ = self.canvas.focus();
        }
        if !e.repeat() && self.keys.insert(key) {
            self.send(&[Message::Key { key, pressed: true }]);
        } else if e.repeat()
            && matches!(
                e.key().as_str(),
                "ArrowUp" | "ArrowDown" | "PageUp" | "PageDown"
            )
        {
            // Re-emit repeat steps for vertical navigation/scroll keys on TV
            // remotes where hold-to-scroll sends repeated keydown without keyup.
            self.send(&[Message::Key { key, pressed: true }]);
        }
    }

    fn on_key_up(&mut self, e: KeyboardEvent) {
        let Some(key) = convert::evdev(&e.code()) else {
            return;
        };
        e.prevent_default();
        if self.keys.remove(&key) {
            self.send(&[Message::Key {
                key,
                pressed: false,
            }]);
        }
    }

    /// Whatever is held when the page loses focus would stay held on the
    /// computer: release keys and buttons, cancel active touches, and stop any
    /// running fling.
    fn on_blur(&mut self, _: web_sys::Event) {
        self.apply_cursor();
        self.stop_fling();
        self.cancel_all_fingers();
        self.zoom.clear_fingers();
        let drag_release = self.touch.cancel_all();
        self.act(&drag_release);
        let keys = std::mem::take(&mut self.keys)
            .into_iter()
            .map(|key| Message::Key {
                key,
                pressed: false,
            });
        let buttons =
            std::mem::take(&mut self.buttons)
                .into_iter()
                .map(|button| Message::PointerButton {
                    button,
                    pressed: false,
                });
        let released: Vec<Message> = keys.chain(buttons).collect();
        self.send(&released);
    }
}

/// Where a pointer event is on the page, in CSS pixels.
fn page_point(event: &PointerEvent) -> (f64, f64) {
    (f64::from(event.client_x()), f64::from(event.client_y()))
}
