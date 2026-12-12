// SPDX-License-Identifier: AGPL-3.0-only
//! The page's pen: pointer events read as a tablet's pen ([`crate::pen`])
//! and sent as they are to a computer that takes one, every sample the
//! browser measured (`getCoalescedEvents`), as soon as it measured it
//! (`pointerrawupdate`, where the browser has it); fingers ignored while
//! the pen draws; and the hooks the page's menu calls to switch it.
//!
//! The menu imports them from `vitral_web.js`, as `www/main.js` does:
//! `setPenMode("auto" | "on" | "off")` (`true` and `false` are "on" and
//! "off"), `penMode()`, `penTaken()`, whether the computer takes a pen, and
//! `penSeen()`, whether a pen was used on the page. The window hears a
//! `vitral-pen` event whenever one of them changes.

use std::cell::{Cell, RefCell};

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::PointerEvent;

use super::input::{listen, FINGER_REACH};
use super::{running, Page, Shared};
use crate::convert;
use crate::pen::{Happened, Kind, Mode, Pens, Reading};

thread_local! {
    /// The pen, followed across sessions; its mode set before the page
    /// starts holds.
    static PENS: RefCell<Pens> = RefCell::new(Pens::default());
    /// The browser gives a pen's moves as `pointerrawupdate`: its
    /// `pointermove`s, which repeat them later, are left.
    static RAW: Cell<bool> = const { Cell::new(false) };
}

/// Listens to what only a pen needs: its moves as soon as measured, its
/// going away from the picture, and the page losing focus.
pub(super) fn attach(page: &Shared) -> Result<(), JsValue> {
    let (canvas, window): (web_sys::EventTarget, web_sys::EventTarget) = {
        let p = page.borrow();
        (p.canvas.clone().into(), p.window.clone().into())
    };
    listen(&canvas, "pointerrawupdate", page, |p, e: PointerEvent| {
        if Kind::of(&e.pointer_type()) == Kind::Pen && takes_pen() {
            RAW.set(true);
            p.pen_samples(&e, Happened::Moved);
        }
    })?;
    listen(&canvas, "pointerleave", page, |p, e: PointerEvent| {
        p.pen(&e, Happened::Gone);
    })?;
    listen(&window, "blur", page, |p, _: web_sys::Event| p.pen_away())?;
    Ok(())
}

/// A new session: the computer takes a pen (`taken`) or not.
pub(super) fn connected(taken: bool) {
    PENS.with_borrow_mut(|p| p.connected(taken));
    changed();
}

/// True if a pen goes as a pen now.
fn takes_pen() -> bool {
    PENS.with_borrow(|p| p.wants(Kind::Pen, 0.0))
}

impl Page {
    /// Reads `e`, which `happened`, as a pen: true if it was the pen's, or
    /// a palm's, and nothing else is to handle it; false if it goes on as
    /// before, as a mouse or a finger.
    pub(super) fn pen(&mut self, e: &PointerEvent, happened: Happened) -> bool {
        let kind = Kind::of(&e.pointer_type());
        if kind == Kind::Pen && PENS.with_borrow_mut(Pens::saw) {
            changed();
        }
        if !PENS.with_borrow(|p| p.wants(kind, js_sys::Date::now())) {
            // A mouse, a finger, or a pen the computer does not take.
            return false;
        }
        if happened == Happened::Moved && kind == Kind::Pen && RAW.get() {
            // Sent already, as it was measured.
            return true;
        }
        let handled = self.pen_samples(e, happened);
        if handled && happened == Happened::Down && kind != Kind::Mouse {
            let _ = self.canvas.set_pointer_capture(e.pointer_id());
        }
        handled
    }

    /// Reads `e` and, for a move, every sample the browser coalesced into
    /// it; sends what they make of the pen. True if handled.
    fn pen_samples(&mut self, e: &PointerEvent, happened: Happened) -> bool {
        let (Some(output), true) = (self.output, self.input_enabled) else {
            return false;
        };
        let samples: Vec<PointerEvent> = match happened {
            Happened::Moved => e
                .get_coalesced_events()
                .iter()
                .filter_map(|s| s.dyn_into().ok())
                .collect(),
            _ => Vec::new(),
        };
        let samples = if samples.is_empty() {
            std::slice::from_ref(e)
        } else {
            &samples[..]
        };
        let rect = self.canvas.get_bounding_client_rect();
        let now = js_sys::Date::now();
        let (mut handled, mut palm, mut send) = (false, false, Vec::new());
        for s in samples {
            let at = convert::to_output_within(
                (
                    f64::from(s.client_x()) - rect.left(),
                    f64::from(s.client_y()) - rect.top(),
                ),
                (rect.width(), rect.height()),
                self.size,
                FINGER_REACH,
            );
            let reading = Reading {
                happened,
                kind: Kind::of(&e.pointer_type()),
                id: e.pointer_id(),
                at,
                buttons: s.buttons(),
                pressure: s.pressure(),
                tilt_x: s.tilt_x(),
                tilt_y: s.tilt_y(),
                twist: s.twist(),
            };
            let out = PENS.with_borrow_mut(|p| p.read(&reading, output, now));
            handled |= out.handled;
            palm |= out.palm;
            send.extend(out.send);
        }
        if palm {
            // The pen came down where a palm rests: what the palm began
            // has no effect.
            self.cancel_all_fingers();
            self.zoom.clear_fingers();
            let released = self.touch.cancel_all();
            self.act(&released);
        }
        self.send(&send);
        handled
    }

    /// The pen goes away, as when the page loses focus.
    fn pen_away(&mut self) {
        if let Some(output) = self.output {
            let gone = PENS.with_borrow_mut(|p| p.away(output));
            self.send(&gone);
        }
    }
}

/// Tells the window that the pen's mode, or what is known of it, changed.
fn changed() {
    if let (Some(window), Ok(event)) = (web_sys::window(), web_sys::Event::new("vitral-pen")) {
        let _ = window.dispatch_event(&event);
    }
}

/// Sets how a pen goes to the computer: "auto", the default, sends a pen
/// as a pen where the computer takes one, and anything else as before;
/// "on" sends one finger as the pen too, for a stylus the browser takes for
/// a finger; "off" sends a pen as before, as a mouse or a finger. `true` and
/// `false` are "on" and "off"; anything else leaves the mode. A pen near
/// the picture goes away first. Returns the mode now.
#[wasm_bindgen(js_name = setPenMode)]
pub fn set_pen_mode(mode: JsValue) -> String {
    let Some(mode) = Mode::named(mode.as_string().as_deref(), mode.as_bool()) else {
        return pen_mode();
    };
    let page = running();
    let mut page = page.as_ref().and_then(|p| p.try_borrow_mut().ok());
    let output = page.as_ref().and_then(|p| p.output).unwrap_or(0);
    let gone = PENS.with_borrow_mut(|p| p.set_mode(mode, output));
    if let Some(page) = page.as_mut() {
        page.send(&gone);
    }
    drop(page);
    changed();
    mode.name().into()
}

/// How a pen goes to the computer: "auto", "on" or "off" ([`set_pen_mode`]).
#[wasm_bindgen(js_name = penMode)]
pub fn pen_mode() -> String {
    PENS.with_borrow(|p| p.mode().name().into())
}

/// True if the computer shown takes a pen, with its pressure.
#[wasm_bindgen(js_name = penTaken)]
pub fn pen_taken() -> bool {
    PENS.with_borrow(Pens::taken)
}

/// True once a pen was used on the page.
#[wasm_bindgen(js_name = penSeen)]
pub fn pen_seen() -> bool {
    PENS.with_borrow(Pens::seen)
}
