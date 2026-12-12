// SPDX-License-Identifier: AGPL-3.0-only
//! Whether a receiver's video can carry what moves, and whether what moves
//! goes as video when found ([`crate::motion::Motion::press`]).

use std::sync::atomic::Ordering;

use super::Latest;

impl Latest {
    /// Says whether a video layer can carry what moves for any receiver:
    /// false while none of them has an encoder that starts and a codec it
    /// decodes ([`crate::video::ReceiverVideo::can_play`]). What moves then
    /// goes exactly, in whole frames, and nothing is chosen to go as video:
    /// neither what the link cannot carry, nor scrolling whose copies do
    /// not pay, nor a finger's drag. The change is said in the log.
    pub fn set_video(&self, possible: bool) {
        let mut slot = crate::lock(&self.slot);
        if slot.no_video == !possible {
            return;
        }
        slot.no_video = !possible;
        slot.unpaid = (0, None);
        if possible {
            eprintln!("motion: a receiver's video can carry what moves");
        } else {
            eprintln!(
                "motion: no receiver's video starts: what moves goes exactly, in whole frames"
            );
        }
    }

    /// Says whether what moves goes as video when found (`Motion::press`):
    /// while a video layer `playing` or the link cannot carry what changes
    /// exactly (`costly`), and only while a video can carry it
    /// ([`Latest::set_video`]). Each change is said in the log, with why.
    pub fn press(&self, playing: bool, costly: bool) {
        let Ok(mut guard) = self.slot.lock() else {
            return;
        };
        let slot = &mut *guard;
        let (playing, costly) = (playing && !slot.no_video, costly && !slot.no_video);
        self.video_showing.store(playing, Ordering::Relaxed);
        // Only the link presses a steady screen's motion ([`Latest::set_steady`]).
        slot.unpressed = playing && slot.steady && !costly;
        let playing = playing && !slot.steady;
        let pressed = playing || costly;
        if slot.pressed != Some(pressed) {
            slot.pressed = Some(pressed);
            let why = match (playing, costly) {
                (true, true) => "a video layer plays and the link cannot carry it exactly",
                (true, false) => "a video layer plays",
                (false, true) => "the link cannot carry it exactly",
                (false, false) => "no video layer plays and the link carries it",
            };
            let how = if pressed { "as video" } else { "exactly" };
            eprintln!("motion: what moves goes {how} when found: {why}");
        }
        if let Some(motion) = &mut slot.motion {
            motion.press(pressed);
        }
    }
}
