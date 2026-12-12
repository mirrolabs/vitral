// SPDX-License-Identifier: AGPL-3.0-only
//! The page's side of [`crate::response_time`]: input noted as it is sent, and
//! pictures as they are drawn; the answers go to the sender's log.

use vitral_proto::Message;
use wasm_bindgen::JsValue;
use web_sys::js_sys::Uint8Array;

use super::Page;
use crate::bridge;
use crate::response_time::{asks, line};

pub(super) use crate::response_time::Response;

impl Page {
    /// Sends input to the computer, and notes when it asks for an answer.
    pub(super) fn send(&mut self, msgs: &[Message]) {
        if msgs.is_empty() {
            return;
        }
        if msgs.iter().any(asks) {
            self.response.asked(bridge::now());
        }
        let encoded: Vec<JsValue> = msgs
            .iter()
            .map(|m| Uint8Array::from(vitral_proto::encode(m).as_slice()).into())
            .collect();
        self.post_link(bridge::message(bridge::INPUT, &encoded));
    }

    /// The picture changed, as drawn now: an answer, if one was awaited.
    pub(super) fn picture_changed(&mut self) {
        if let Some(answers) = self.response.changed(bridge::now()) {
            let note = bridge::message(bridge::NOTE, &[line(answers).into()]);
            self.post_link(note);
        }
    }
}
