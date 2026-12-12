// SPDX-License-Identifier: AGPL-3.0-only
//! "USB" over the screen for a few seconds when a session starts through a
//! USB cable (docs/usb.md), where the page shows how it is linked. The link
//! side says how a WebTransport link goes; a page the computer served
//! itself, linked by its WebSocket, asked the computer (`www/main.js`,
//! [`served_via`]). The badge keeps the last answer in `data-via`, for
//! tests.

use std::cell::RefCell;

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::Document;

use crate::bridge;

/// How long the badge shows, in milliseconds.
const SHOWN_MS: i32 = 4000;

/// A session started, through `via` as the link side says it ("usb",
/// "network", or "" over the WebSocket); or, with `via` absent, the link
/// closed.
pub(super) fn connected(document: &Document, via: Option<&str>) {
    let Some(badge) = document.get_element_by_id("via") else {
        return;
    };
    let via = match via {
        Some("") => served_through(),
        Some(via) => via.to_owned(),
        // Closed: the badge goes, the last answer stays.
        None => {
            let _ = badge.toggle_attribute_with_force("hidden", true);
            return;
        }
    };
    let _ = badge.set_attribute("data-via", &via);
    let usb = via == "usb";
    let _ = badge.toggle_attribute_with_force("hidden", !usb);
    if usb {
        let hide = Closure::once_into_js(move || {
            let _ = badge.toggle_attribute_with_force("hidden", true);
        });
        bridge::set_timeout(hide.unchecked_ref(), SHOWN_MS);
    }
}

thread_local! {
    /// How the computer that served this page says it came ([`served_via`]).
    static SERVED_VIA: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Tells the page how the computer that served it says the page came:
/// "usb" or "network", or "" when it did not say. `www/main.js` asks it
/// before the page starts.
#[wasm_bindgen(js_name = servedVia)]
pub fn served_via(answer: &str) {
    SERVED_VIA.with(|kept| answer.clone_into(&mut kept.borrow_mut()));
}

/// How the computer that served this page says it came ([`served_via`]).
pub(super) fn served_through() -> String {
    SERVED_VIA.with(|kept| kept.borrow().clone())
}
