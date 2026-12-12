// SPDX-License-Identifier: AGPL-3.0-only
//! A screen tuned for a link whose rate and round trip vary, as a Wi-Fi
//! link's do ([`crate::video::VideoSettings::steady`]).
//!
//! What starts video on it, and how long it plays, is
//! [`crate::motion::Motion`]'s steady part. What moves goes as video when
//! found only while the link cannot carry it exactly ([`Latest::press`]),
//! not because a video layer plays: a menu's small animation started the
//! video layer, which pressed what moves, which kept the animation playing
//! as video, and the area went from the video to exact and back every
//! second.

use std::time::Instant;

use super::{Latest, Slot};
use crate::motion::Motion;

impl Latest {
    /// Makes the screen steady, or not; the Windows sender makes its
    /// screens steady before their first picture.
    pub fn set_steady(&self, steady: bool) {
        let mut slot = crate::lock(&self.slot);
        slot.steady = steady;
        if let Some(motion) = slot.motion.take() {
            slot.motion = Some(motion.steady(steady));
        }
    }
}

impl Latest {
    /// The rule that keeps what changed from starting video now
    /// ([`Motion::why_no_start`]), for the log; when a window moves or
    /// content scrolled, also whether a video layer that shows would have
    /// pressed the motion on a screen that is not steady.
    pub fn why_no_start(&self, now: Instant) -> String {
        let slot = crate::lock(&self.slot);
        let Some(motion) = slot.motion.as_ref() else {
            return "no picture yet".into();
        };
        let why = motion.why_no_start(now);
        if slot.unpressed && why.starts_with("burst held back") {
            format!("{why}; the press rule: only the link presses a steady screen")
        } else {
            why
        }
    }
}

impl Slot {
    /// The motion of a screen of `w` by `h` pixels, as it is tuned: steady,
    /// and confined to the window that moves if the windows decide where
    /// the video shows ([`Latest::set_window_aware`]).
    pub(super) fn new_motion(&self, w: u32, h: u32) -> Motion {
        Motion::new(w, h)
            .steady(self.steady)
            .confined(self.windows.aware)
    }
}
