// SPDX-License-Identifier: AGPL-3.0-only
//! Tabs of this browser that show the same computer's screen. A page that
//! takes the screen tells the others (a `BroadcastChannel` of the page's
//! origin); a page whose screen goes to another device then tells a tab of
//! its own browser from another device. One that lost it to a tab says so,
//! and takes it back when it is seen again: the tab the user looks at has the
//! screen, and a hidden tab never takes it from a tab that has it, so two
//! tabs never take it from each other again and again.
//!
//! The page that may have the screen holds a lock of the browser's (Web
//! Locks, `navigator.locks`), which the browser lets go of when that page
//! is closed, reloaded or crashes. Each page that lost the screen to a tab
//! waits for the lock, in turn: the first to get it takes the screen back by
//! itself ([`crate::tabs::freed`]). Where the browser has no such lock (a
//! page served over plain HTTP), a page that has the screen says it leaves
//! as it is closed, and a tab that lost the screen to it and is seen takes
//! it back.

use std::cell::{Cell, RefCell};

use js_sys::{Function, Promise, Reflect};
use wasm_bindgen::prelude::*;
use web_sys::{BroadcastChannel, MessageEvent};

use crate::bridge;
use crate::tabs::Freed;

/// The channel's name, and what a page says on it: that it takes the
/// screen, that it lost the screen to another device, and that it leaves
/// with the screen.
const CHANNEL: &str = "vitral-tabs";
const TOOK: &str = "took";
const DEVICE: &str = "device";
const LEFT: &str = "left";
/// The name of the lock the page that may have the screen holds.
const LOCK: &str = "vitral-screen";
/// How long a page that lost the screen to another device holds the lock
/// after it said so, in milliseconds: the other tabs hear it before the
/// lock frees, and leave the screen to that device.
const DEVICE_LET_GO_MS: i32 = 250;

thread_local! {
    static OPEN: RefCell<Option<BroadcastChannel>> = const { RefCell::new(None) };
    static OTHER_TOOK_AT: Cell<f64> = const { Cell::new(f64::NEG_INFINITY) };
    static LOST_TO_TAB: Cell<bool> = const { Cell::new(false) };
    /// This page took the screen and did not lose it since.
    static HAS_SCREEN: Cell<bool> = const { Cell::new(false) };
    /// What lets go of the lock this page holds, if it holds it.
    static HELD: RefCell<Option<Function>> = const { RefCell::new(None) };
    /// The request for the lock this page waits on, by its number; a
    /// request given up lets go of the lock at once when it gets it.
    static WAITING: Cell<Option<u32>> = const { Cell::new(None) };
    static REQUESTS: Cell<u32> = const { Cell::new(0) };
}

/// The channel, opened and listened to on first use.
fn channel() -> Option<BroadcastChannel> {
    OPEN.with(|open| {
        if open.borrow().is_none() {
            let channel = BroadcastChannel::new(CHANNEL).ok()?;
            let heard = Closure::<dyn FnMut(MessageEvent)>::new(|e: MessageEvent| {
                heard(e.data().as_string().as_deref().unwrap_or_default());
            });
            channel.set_onmessage(Some(heard.as_ref().unchecked_ref()));
            heard.forget();
            leave_on_close();
            *open.borrow_mut() = Some(channel);
        }
        open.borrow().clone()
    })
}

fn say(what: &str) {
    if let Some(channel) = channel() {
        let _ = channel.post_message(&what.into());
    }
}

/// Acts on what another tab said.
fn heard(what: &str) {
    match what {
        TOOK => OTHER_TOOK_AT.with(|at| at.set(js_sys::Date::now())),
        // The screen is another device's: this page no longer waits for it.
        DEVICE => {
            LOST_TO_TAB.with(|lost| lost.set(false));
            WAITING.with(|w| w.set(None));
        }
        // Without locks, the tab that had the screen says it was closed.
        LEFT if !has_locks() => {
            let seen = web_sys::window()
                .and_then(|w| w.document())
                .is_some_and(|d| !d.hidden());
            if seen && lost_to_tab() {
                take_back();
            }
        }
        _ => {}
    }
}

/// This page takes the screen, or shows it: the other tabs hear it, before
/// the computer tells them they lost it.
pub(super) fn took() {
    LOST_TO_TAB.with(|lost| lost.set(false));
    HAS_SCREEN.with(|has| has.set(true));
    say(TOOK);
    want();
}

/// This page lost the screen to another page: true if it was a tab of this
/// browser, which [`lost_to_tab`] then remembers. One lost to a tab waits
/// for that tab to let go of it; one lost to another device lets the other
/// tabs know.
pub(super) fn lost() -> bool {
    let by_tab = crate::tabs::from_tab(js_sys::Date::now(), OTHER_TOOK_AT.with(Cell::get));
    LOST_TO_TAB.with(|lost| lost.set(by_tab));
    HAS_SCREEN.with(|has| has.set(false));
    if by_tab {
        let_go();
        want();
    } else {
        say(DEVICE);
        WAITING.with(|w| w.set(None));
        let later = Closure::once_into_js(let_go);
        bridge::set_timeout(later.unchecked_ref(), DEVICE_LET_GO_MS);
    }
    by_tab
}

/// True while the screen is another tab's, since this page lost it to one.
pub(super) fn lost_to_tab() -> bool {
    LOST_TO_TAB.with(Cell::get)
}

/// `navigator.locks`, where the browser has it.
fn locks() -> Option<JsValue> {
    let window = web_sys::window()?;
    let locks = Reflect::get(&window.navigator(), &"locks".into()).ok()?;
    (!locks.is_undefined() && !locks.is_null()).then_some(locks)
}

fn has_locks() -> bool {
    locks().is_some()
}

/// Asks for the lock, unless this page holds it or waits for it already.
fn want() {
    let busy = HELD.with(|h| h.borrow().is_some()) || WAITING.with(Cell::get).is_some();
    let Some(locks) = locks().filter(|_| !busy) else {
        return;
    };
    let Ok(request) =
        Reflect::get(&locks, &"request".into()).and_then(|r| r.dyn_into::<Function>())
    else {
        return;
    };
    let number = REQUESTS.with(|r| {
        let next = r.get().wrapping_add(1);
        r.set(next);
        next
    });
    WAITING.with(|w| w.set(Some(number)));
    let granted = Closure::once_into_js(move |_: JsValue| -> JsValue {
        if WAITING.with(Cell::get) != Some(number) {
            // Given up meanwhile: let go of it at once.
            return Promise::resolve(&JsValue::UNDEFINED).into();
        }
        WAITING.with(|w| w.set(None));
        let mut let_go: Option<Function> = None;
        let held = Promise::new(&mut |resolve, _| let_go = Some(resolve));
        HELD.with(|h| *h.borrow_mut() = let_go);
        bridge::soon(freed);
        held.into()
    });
    if let Ok(asked) = request.call2(&locks, &LOCK.into(), &granted) {
        // A request ends when the page closes: nothing to report.
        let ignore = Closure::once(|_: JsValue| {});
        if let Ok(asked) = asked.dyn_into::<Promise>() {
            let _ = asked.catch(&ignore);
        }
        ignore.forget();
    }
}

/// Lets go of the lock, if this page holds it.
fn let_go() {
    if HAS_SCREEN.with(Cell::get) {
        return;
    }
    if let Some(release) = HELD.with(|h| h.borrow_mut().take()) {
        let _ = release.call0(&JsValue::UNDEFINED);
    }
}

/// This page got the lock: the tab that had the screen let go of it. A page
/// that lost the screen to that tab takes it back: at once if seen, else
/// after a moment, unless a tab took the screen meanwhile.
fn freed() {
    let hidden = web_sys::window()
        .and_then(|w| w.document())
        .is_none_or(|d| d.hidden());
    match crate::tabs::freed(lost_to_tab(), hidden) {
        // A page that has no screen to keep passes the lock on.
        Freed::Keep => let_go(),
        Freed::TakeBack => take_back(),
        Freed::TakeBackAfter(ms) => {
            let at = js_sys::Date::now();
            let later = Closure::once_into_js(move || {
                let other = OTHER_TOOK_AT.with(Cell::get);
                if crate::tabs::still_takes_back(lost_to_tab(), other, at) {
                    take_back();
                } else if lost_to_tab() {
                    // Another tab has it again: this page waits its turn.
                    let_go();
                    want();
                }
            });
            bridge::set_timeout(later.unchecked_ref(), ms);
        }
    }
}

/// Takes the screen back from the tab that had it, as when this page is
/// seen again.
fn take_back() {
    if let Some(page) = super::running() {
        if let Ok(mut p) = page.try_borrow_mut() {
            p.take_back_from_tab();
        }
    }
}

/// Says on the channel, as this page is closed, that it leaves with the
/// screen: for browsers without locks.
fn leave_on_close() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let gone = Closure::<dyn FnMut()>::new(|| {
        if HAS_SCREEN.with(Cell::get) && !has_locks() {
            say(LEFT);
        }
    });
    let _ = window.add_event_listener_with_callback("pagehide", gone.as_ref().unchecked_ref());
    gone.forget();
}
