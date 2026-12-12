// SPDX-License-Identifier: AGPL-3.0-only
//! The receiver core's events about the session rather than its pictures:
//! the greeting, an output announced, a frame completed, and the sender's
//! second word of features.

use super::*;

impl Connection {
    /// The sender greeted the page with `negotiated` features: the page
    /// hears that the session started, and the sender gets what it waits
    /// for before it makes the screen.
    pub(super) fn greeted(&mut self, negotiated: u32) {
        self.step("greeted");
        // Until the first picture, the computer may be preparing the
        // screen, as Windows does for a new device: said, not a blank wait.
        // A link opened again keeps the last picture.
        if self.startup.first.is_none() {
            self.post(bridge::SHOW, &[status::PREPARING.into(), "".into()], None);
        }
        self.health.restart();
        self.reports_taken(negotiated);
        let drawing = if self.rgba {
            format!("a 2D canvas: {}", self.why_2d)
        } else {
            "WebGL".into()
        };
        self.health
            .notes
            .push(format!("vitral: the page draws with {drawing}"));
        // The second word of features first, where both have one (spec
        // section 4.2.1); the window list comes after it.
        self.windows_reset();
        if let Some(features) = self.receiver.features() {
            self.send(&[features]);
        }
        // The display's rate before the size, which the sender waits for:
        // both are known when it makes the screen.
        self.send_display_rate();
        if let Some((width, height)) = self.device.screen {
            if negotiated & caps::SCREEN_SIZE != 0 {
                self.send(&[Message::ScreenSize { width, height }]);
            }
        }
        let input = negotiated & caps::INPUT != 0;
        let fingers = input && negotiated & caps::TOUCH != 0;
        let text = input && negotiated & caps::TEXT != 0;
        // Known once the sender's second word came: said again then.
        let pen = input && self.receiver.negotiated_more() & caps::more::PEN != 0;
        let via = self.via().into();
        self.post(
            bridge::CONNECTED,
            &[input.into(), fingers.into(), text.into(), via, pen.into()],
            None,
        );
        self.post(bridge::SHAPE, &["default".into()], None);
    }

    /// The sender announced `output`, `width` by `height` pixels. The page
    /// shows the first output announced, and that one again when its size
    /// changes.
    pub(super) fn output_configured(&mut self, output: u16, width: u32, height: u32) {
        if !self.output.is_none_or(|o| o == output) {
            return;
        }
        self.output = Some(output);
        // Videos left from an earlier session that the output no longer
        // holds go now; the others, once drawn over.
        let gone: Vec<u32> = self
            .direct
            .iter()
            .filter(|(_, r)| !r.fits_in(width, height))
            .map(|(&layer, _)| layer)
            .collect();
        for layer in gone {
            self.direct.remove(&layer);
            self.post(bridge::VIDEO_GONE, &[layer.into()], None);
        }
        self.pending_output = Some((output, width, height, false));
        self.reveal.configure(width, height);
        self.step(&format!("screen {width}x{height} announced"));
    }

    /// The sender completed frame `seq` of `output`: acknowledged at once,
    /// unless it was as it arrived ([`Connection::film_queued`]), then
    /// applied.
    pub(super) fn frame_completed(&mut self, output: u16, seq: u64, sent_us: u64) {
        self.acknowledge(output, seq, sent_us);
        if let Some(pending) = self.pending_output.as_mut() {
            pending.3 |= pending.0 == output;
        }
        self.frame_applied();
        self.check(output, seq);
    }

    /// The sender's second word of features came, `more`: the page hears
    /// whether the computer takes a pen, whether it scrolls by a finger's
    /// distance, and whether its windows come only once its user logs in
    /// again.
    pub(super) fn features(&mut self, more: u32) {
        let negotiated = self.receiver.negotiated().unwrap_or(0);
        let input = negotiated & caps::INPUT != 0;
        let pen = input && more & caps::more::PEN != 0;
        self.post(bridge::PEN_TAKEN, &[pen.into()], None);
        // Fingers go as touches where the computer takes them.
        let scrolls =
            input && negotiated & caps::TOUCH == 0 && more & caps::more::FINGER_SCROLL != 0;
        self.post(bridge::FINGER_SCROLL, &[scrolls.into()], None);
        let after_login = caps::more::WINDOWS_AFTER_LOGIN;
        if more & (caps::more::WINDOWS | after_login) == after_login {
            self.post(bridge::WINDOWS_AFTER_LOGIN, &[], None);
        }
    }
}
