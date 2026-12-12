// SPDX-License-Identifier: AGPL-3.0-only
//! Scrolling that goes on after a quick slide of a finger, as on a phone:
//! the wheel keeps turning at the finger's speed, slowing down, until it
//! stops or another finger touches. A timer runs only while it does.

use std::rc::Rc;

use vitral_proto::Message;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use super::{Page, Shared};

/// How often the wheel turns, in milliseconds.
const EVERY_MS: i32 = 16;
/// How much of its speed it keeps at each turn.
const KEEPS: f64 = 0.94;
/// Below this speed, in wheel units a millisecond, it stops.
const STOPS_BELOW: f64 = 0.05;

/// A fling: its speed in wheel units a millisecond, what is left of a wheel
/// unit to send, and the timer while it runs.
#[derive(Default)]
pub(super) struct Fling {
    speed: (f64, f64),
    left: (f64, f64),
    timer: Option<i32>,
    tick: Option<js_sys::Function>,
}

/// Makes the function the timer calls, for `page`.
pub(super) fn attach(page: &Shared) {
    let shared = Rc::clone(page);
    let closure = Closure::<dyn FnMut()>::new(move || {
        if let Ok(mut p) = shared.try_borrow_mut() {
            p.fling_tick();
        }
    });
    page.borrow_mut().fling.tick =
        Some(closure.as_ref().unchecked_ref::<js_sys::Function>().clone());
    closure.forget();
}

impl Page {
    /// Starts a fling at `speed`, in wheel units a millisecond.
    pub(super) fn start_fling(&mut self, speed: (f64, f64)) {
        self.stop_fling();
        self.fling.speed = speed;
        self.fling.left = (0.0, 0.0);
        let Some(tick) = &self.fling.tick else {
            return;
        };
        self.fling.timer = self
            .window
            .set_interval_with_callback_and_timeout_and_arguments_0(tick, EVERY_MS)
            .ok();
    }

    /// Stops a fling, if one runs.
    pub(super) fn stop_fling(&mut self) {
        if let Some(timer) = self.fling.timer.take() {
            self.window.clear_interval_with_handle(timer);
        }
    }

    fn fling_tick(&mut self) {
        let f = &mut self.fling;
        f.speed = (f.speed.0 * KEEPS, f.speed.1 * KEEPS);
        if f.speed.0.hypot(f.speed.1) < STOPS_BELOW {
            self.stop_fling();
            return;
        }
        let ms = f64::from(EVERY_MS);
        f.left = (f.left.0 + f.speed.0 * ms, f.left.1 + f.speed.1 * ms);
        let (h, v) = (f.left.0.trunc(), f.left.1.trunc());
        f.left = (f.left.0 - h, f.left.1 - v);
        if (h != 0.0 || v != 0.0) && self.input_enabled {
            self.send(&[Message::PointerAxis {
                horizontal: h as i32,
                vertical: v as i32,
            }]);
        }
    }
}
