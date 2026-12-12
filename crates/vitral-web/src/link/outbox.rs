// SPDX-License-Identifier: AGPL-3.0-only
//! What the link side tells the page to draw, gathered over one turn and
//! sent as one message ([`bridge::BATCH`]).
//!
//! A commit reaches the page as exact pixels ([`bridge::DRAW`]), a mask
//! ([`bridge::VIDEO_MASK`]) and a decoded picture ([`bridge::VIDEO`]). Sent
//! each as its own message, the page could present between two of them: the
//! mask of a commit over the picture of the one before, or exact pixels
//! beside a video tile not yet closed, for one paint, which showed as an
//! outline of tiles around a window that changed size. The link side queues
//! them instead, and a microtask at the end of the turn sends them
//! together; the page applies the whole message in one task, and presents
//! after it.

use std::cell::RefCell;

use js_sys::Array;
use wasm_bindgen::JsValue;

use super::Shared;
use crate::bridge;

/// The messages of this turn, and what each hands over.
#[derive(Default)]
pub(super) struct Outbox {
    queued: RefCell<Vec<(JsValue, Option<JsValue>)>>,
}

/// True for the messages that change what the page draws: they are
/// applied together.
pub(super) fn drawn(tag: &str) -> bool {
    [
        bridge::OUTPUT,
        bridge::DRAW,
        bridge::VIDEO,
        bridge::VIDEO_PLACE,
        bridge::VIDEO_GONE,
        bridge::VIDEO_MASK,
        bridge::CURSOR_AT,
    ]
    .contains(&tag)
}

impl Outbox {
    /// True if nothing is queued.
    pub(super) fn is_empty(&self) -> bool {
        self.queued.borrow().is_empty()
    }

    /// Queues `message`; true if it is the first of the turn, for which a
    /// flush is to be asked.
    pub(super) fn push(&self, message: JsValue, transfer: Option<&JsValue>) -> bool {
        let mut queued = self.queued.borrow_mut();
        queued.push((message, transfer.cloned()));
        queued.len() == 1
    }
}

/// Sends the page what `conn` queued, as one message: a lone message as it
/// is, several as a [`bridge::BATCH`].
pub(super) fn flush(conn: &Shared) {
    let Ok(c) = conn.try_borrow() else {
        // Busy: after it.
        let conn = conn.clone();
        bridge::soon(move || flush(&conn));
        return;
    };
    let queued = std::mem::take(&mut *c.outbox.queued.borrow_mut());
    if queued.is_empty() {
        return;
    }
    let (messages, transfer) = (Array::new(), Array::new());
    for (message, handed) in &queued {
        messages.push(message);
        if let Some(handed) = handed {
            transfer.push(handed);
        }
    }
    let message = if messages.length() == 1 {
        messages.get(0)
    } else {
        bridge::message(bridge::BATCH, &[messages.into()])
    };
    let transfer: JsValue = transfer.into();
    (c.post)(message, Some(&transfer));
}
