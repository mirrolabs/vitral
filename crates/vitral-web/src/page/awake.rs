// SPDX-License-Identifier: AGPL-3.0-only
//! Keeps the screen on while the page shows a computer's screen, through
//! the browser's screen wake lock: a phone or tablet would otherwise dim
//! and sleep after a while without a touch, as if nothing were on it.
//!
//! The browser lets go of the lock whenever the page is hidden, so the page
//! asks again when it is seen again, and on each tap, which some browsers
//! want before they grant it. The system may also let go of it while the
//! page is seen, as to save battery: the page then asks again at once,
//! rather than at the next tap, which a user watching a video does not
//! make, and the screen would go dark. Where the browser has no such lock
//! (an older one, or a page served over plain HTTP), nothing happens.

use std::cell::Cell;
use std::rc::Rc;

use js_sys::{Function, Promise, Reflect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{EventTarget, Window};

/// The screen wake lock: held, or being asked for.
#[derive(Default)]
pub(super) struct Awake {
    held: Rc<Cell<bool>>,
    asking: Rc<Cell<bool>>,
}

impl Awake {
    /// True while the screen is kept on.
    pub(super) fn held(&self) -> bool {
        self.held.get()
    }

    /// Asks for the lock, unless it is held or being asked for.
    pub(super) fn keep(&self, window: &Window) {
        ask(window, self.held.clone(), self.asking.clone());
    }
}

/// How long after the lock was let go, while the page is seen, it is asked
/// for again, in milliseconds.
const ASK_AGAIN_MS: i32 = 1000;

/// Asks for the lock, unless it is held or being asked for; asks again when
/// the system lets go of it while the page is seen.
fn ask(window: &Window, held: Rc<Cell<bool>>, asking: Rc<Cell<bool>>) {
    {
        if held.get() || asking.get() {
            return;
        }
        let Some((lock, request)) = request_function(window) else {
            return;
        };
        let Some(promise) = request
            .call1(&lock, &"screen".into())
            .ok()
            .and_then(|p| p.dyn_into::<Promise>().ok())
        else {
            return;
        };
        asking.set(true);
        let (held_now, asking_now) = (held.clone(), asking.clone());
        let page = window.clone();
        let granted = Closure::once(move |sentinel: JsValue| {
            asking_now.set(false);
            held_now.set(true);
            // The browser lets go of it when the page is hidden, and the
            // system may while it is seen: then it is asked for again.
            let released = Closure::<dyn FnMut()>::new(move || {
                held_now.set(false);
                let seen = page.document().is_some_and(|d| !d.hidden());
                if seen {
                    let (window, held, asking) =
                        (page.clone(), held_now.clone(), asking_now.clone());
                    let again = Closure::once_into_js(move || ask(&window, held, asking));
                    let _ = page.set_timeout_with_callback_and_timeout_and_arguments_0(
                        again.unchecked_ref(),
                        ASK_AGAIN_MS,
                    );
                }
            });
            if let Ok(target) = sentinel.dyn_into::<EventTarget>() {
                let _ = target
                    .add_event_listener_with_callback("release", released.as_ref().unchecked_ref());
            }
            released.forget();
        });
        let refused = Closure::once(move |_: JsValue| asking.set(false));
        let _ = promise.then2(&granted, &refused);
        // Each is called once, by the browser; asking is rare (a tap, the
        // page seen again), so what they keep is small.
        granted.forget();
        refused.forget();
    }
}

/// `navigator.wakeLock` and its `request`, where the browser has them.
fn request_function(window: &Window) -> Option<(JsValue, Function)> {
    let lock = Reflect::get(&window.navigator(), &"wakeLock".into()).ok()?;
    if lock.is_undefined() || lock.is_null() {
        return None;
    }
    let request = Reflect::get(&lock, &"request".into())
        .ok()?
        .dyn_into::<Function>()
        .ok()?;
    Some((lock, request))
}
