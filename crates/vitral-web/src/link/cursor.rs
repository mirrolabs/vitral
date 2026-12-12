// SPDX-License-Identifier: AGPL-3.0-only
//! The sender's cursor, for the page: its picture, and where it is, which
//! goes at once, ahead of the pictures waiting.

use super::*;

impl Connection {
    /// Sends the page the cursor's picture when it changed, as RGBA with
    /// straight alpha, for the page to show it as its own pointer.
    pub(super) fn post_cursor(&mut self) {
        let Some(image) = self.receiver.cursor_image() else {
            return;
        };
        if self.cursor_serial == Some(image.serial) {
            return;
        }
        let rgba: Vec<u8> = image
            .pixels
            .iter()
            .flat_map(|p| {
                let [a, r, g, b] = p.to_be_bytes();
                [r, g, b, a]
            })
            .collect();
        let args = [
            JsValue::from_f64(image.serial as f64),
            image.width.into(),
            image.height.into(),
            image.hot_x.into(),
            image.hot_y.into(),
            Uint8Array::from(rgba.as_slice()).into(),
            image.density.into(),
        ];
        self.cursor_serial = Some(image.serial);
        self.post(bridge::CURSOR, &args, None);
    }

    /// Unreliable cursor datagram: applied immediately without waiting behind
    /// the frame backlog or video decoder, eliminating head-of-line cursor stalls.
    pub(super) fn on_datagram(&mut self, bytes: &[u8]) {
        if !matches!(self.stage, Stage::Ready(_)) {
            return;
        }
        let Some(msg) = self.cursor_opener.open(bytes) else {
            return;
        };
        if self.receiver.handle(msg).is_ok() {
            self.post_cursor_at();
            if self.film_cursor() {
                self.resume();
            }
        }
    }

    /// Posts the cursor position when it changed, bypassing frame compositing.
    pub(super) fn post_cursor_at(&mut self) {
        let Some(output) = self.output else {
            return;
        };
        let at = if self.cursor_local {
            None
        } else {
            self.receiver.cursor_at(output)
        };
        if at != self.cursor_at {
            self.cursor_at = at;
            let (x, y) = at.unwrap_or((0, 0));
            self.post(
                bridge::CURSOR_AT,
                &[at.is_some().into(), x.into(), y.into()],
                None,
            );
        }
    }
}
