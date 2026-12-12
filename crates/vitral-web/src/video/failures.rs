// SPDX-License-Identifier: AGPL-3.0-only
//! What the link side does when a video decoder fails, or hands a picture
//! over too late to be waited for.

use vitral_proto::{caps, Message};

use super::{DECODE_WAIT_MS, MISSED_AT_MOST};
use crate::bridge;
use crate::link::Connection;

impl Connection {
    /// A 4:4:4 decoder could not decode in hardware: the page offers no
    /// 4:4:4 from now on and links again, so that the sender goes on in
    /// 4:2:0, rather than decode on the processor.
    pub(super) fn give_up_444(&mut self) {
        if self.video_caps & caps::VIDEO_444 == 0 {
            return;
        }
        self.video_caps &= !caps::VIDEO_444;
        self.health
            .notes
            .push("vitral: the 4:4:4 video decoder failed; linking again in 4:2:0".into());
        let this = self.this.clone();
        bridge::soon(move || {
            if let Some(conn) = this.upgrade() {
                // The next `Hello` offers what the page now offers.
                crate::link::resume(&conn);
            }
        });
    }

    /// The decoder failed: ask the sender for a key frame to start again.
    pub(super) fn video_failed(&mut self, layer: u32, serial: u64) {
        let Some(video) = self.videos.get_mut(&layer) else {
            return;
        };
        if video.serial != serial {
            return;
        }
        if video.decoder.unusable() {
            self.give_up_444();
            return;
        }
        video.needs_keyframe = true;
        // The frames given ahead went with the decoder that failed.
        video.ahead.clear();
        self.send(&[Message::VideoKeyframeRequest { layer }]);
        if self.waiting.is_some_and(|(l, _)| l == layer) {
            self.stop_waiting();
        }
    }

    /// The decoder of `layer` did not hand over the picture of frame
    /// `index`, waited for, in time. If that frame is the only one inside
    /// it, the decoder holds each frame back until the next is given, and is
    /// not waited for again; nor is one that missed [`MISSED_AT_MOST`]
    /// pictures in a row. The sender's log says so.
    pub(super) fn missed(&mut self, layer: u32, index: u64) {
        let Some(video) = self.videos.get_mut(&layer) else {
            return;
        };
        if !video.holds && video.frames.alone_inside(index) {
            video.holds = true;
            self.health.notes.push(format!(
                "vitral: the video decoder holds each frame back until the next is given \
                 (frame {index} alone gave no picture within {DECODE_WAIT_MS} ms); the screen \
                 no longer waits for its pictures, and tiles open on the picture of their \
                 own frame"
            ));
            return;
        }
        video.missed = video.missed.saturating_add(1);
        if video.missed == MISSED_AT_MOST {
            self.health.notes.push(format!(
                "vitral: the video decoder missed {MISSED_AT_MOST} pictures in a row \
                 within {DECODE_WAIT_MS} ms; the screen no longer waits for it"
            ));
        }
    }
}
