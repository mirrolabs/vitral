// SPDX-License-Identifier: AGPL-3.0-only
//! A video layer at rest: while nothing moves on the screen, or once its
//! area has stayed still for [`STILL`] (a video paused, a window minimized
//! over it), the layer is hidden and the area goes losslessly below it, so
//! the still picture is exact rather than the video's last, coded picture;
//! once something moves again, the layer shows at once, with no new
//! encoder and no key frame: its encoder and the receiver's decoder both
//! kept its last picture, and its next one is the change from it. Video
//! only while it moves.

use std::time::{Duration, Instant};

use vitral_engine::{Engine, Placement};
use vitral_proto::Rect;

use super::ReceiverVideo;
use crate::Result;

/// What moves on the screen now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Moving {
    /// Enough to show a hidden layer: sustained motion, or a picture that
    /// changed much of the screen.
    pub starts: bool,
    /// Enough to keep a shown layer: what started still changing, if less.
    pub goes_on: bool,
    /// Exact copies are holding video back (a window moves or content scrolls):
    /// an empty masked layer rests at once instead of waiting `REST_AFTER`.
    pub hold_exact: bool,
}

/// How long an area must stay still for its video layer to rest.
const STILL: Duration = Duration::from_millis(200);
/// How long an area must stay still after a change before a shown layer
/// emits its trailing flush pictures: longer than a 24–60 fps video frame
/// interval so active playback does not encode duplicate frames between real
/// pictures, yet well before [`STILL`] so decoder queues still drain once
/// motion stops.
pub(super) const FLUSH_AFTER: Duration = Duration::from_millis(60);
/// How many pictures of the still screen a shown layer sends once what
/// moved stops, before it hides: the first pictures of a still screen are
/// coarse where it last moved, and each one after sharpens it, so the layer
/// hides when its picture is as sharp as the exact one that takes its
/// place, rather than with a jolt from soft to sharp.
pub(super) const SHARPEN: u8 = 6;
/// The trailing pictures a layer sends once its area stops changing: for a
/// layer shown only in its moving tiles, two, which flush a decoder's
/// queue, as its tiles go back to exact whole; otherwise [`SHARPEN`].
/// Each picture holds the sender for its coding time.
pub(super) fn trailing(masked: bool) -> u8 {
    if masked {
        2
    } else {
        SHARPEN
    }
}

/// The pictures that sharpen a hidden layer after it caught up: none for
/// a layer shown only in its moving tiles, whose still ones show exact.
pub(super) fn refine(masked: bool) -> u8 {
    if masked {
        0
    } else {
        REFINE
    }
}

/// How long what changed below a hidden layer must stay still before the
/// layer takes one picture of it, unseen: after the exact picture has gone,
/// and not for each letter typed.
pub(super) const REFRESH: Duration = Duration::from_millis(400);
/// How many more pictures of the still screen a hidden layer sends after
/// catching up: the first, carrying all that changed within one picture's
/// bits, is coarse, and each one after sharpens what stays still, so the
/// next motion starts from a picture as sharp as the exact one, not with a
/// moment of blocks.
pub(super) const REFINE: u8 = 4;
/// The longest a hidden layer goes without a frame: a decoder or encoder
/// left idle longer may be put to sleep, and the next motion would wait for
/// it to wake, or for a key frame.
pub(super) const AWAKE: Duration = Duration::from_secs(5);

impl ReceiverVideo {
    /// Hides the video layer while nothing `moving` on the screen or once
    /// its area stayed still, or shows it again once something moves;
    /// returns the area to send losslessly when it hides.
    pub fn rest(
        &mut self,
        engine: &mut Engine,
        now: Instant,
        moving: Moving,
    ) -> Result<Option<Rect>> {
        let Some(layer) = &mut self.layer else {
            return Ok(None);
        };
        let hold_exact = moving.hold_exact;
        let moving = if layer.hidden {
            moving.starts
        } else {
            moving.goes_on
        };
        // A shown layer hides only once its trailing pictures of the still
        // screen are sent: the exact picture then takes the place of one
        // just as sharp, and the swap is not seen.
        let settled = !layer.pending && layer.flushing == 0;
        // Shown only in the tiles that move ([`super::tiles`]): it hides
        // once no tile has shown it for a while, or at once if empty while
        // exact copies hold video back, with nothing to send again, as each
        // tile went back to exact on its own.
        let masked = layer
            .tiles
            .as_ref()
            .map(|t| t.rests(now) || (hold_exact && t.is_empty()));
        let still = match masked {
            Some(rests) => !moving && (layer.hidden || rests),
            None => {
                !moving && (layer.hidden || settled)
                    || layer.started
                        && resting(layer.last_change, layer.pending, layer.flushing, now)
            }
        };
        if still == layer.hidden {
            return Ok(None);
        }
        layer.hidden = still;
        if !still {
            // Shown again: its next picture is the screen as it is now, the
            // change from its last one.
            layer.pending = true;
            if let Some(tiles) = &mut layer.tiles {
                tiles.active_at(now);
            }
        }
        let area = layer.area;
        engine.place_layer(
            self.place.layer,
            Placement {
                x: area.x as i32,
                y: area.y as i32,
                z: self.place.z,
                visible: !still,
            },
        )?;
        Ok((still && masked.is_none()).then_some(area))
    }
}

/// True once an area that last changed at `last_change` stayed still for
/// [`STILL`], with no picture of it still to send.
fn resting(last_change: Instant, pending: bool, flushing: u8, now: Instant) -> bool {
    !pending && flushing == 0 && now.saturating_duration_since(last_change) >= STILL
}

/// Inputs to [`picture_due`], separated from [`super::VideoLayer`] so the
/// cadence can be tested without starting a platform encoder.
#[derive(Clone, Copy)]
pub(super) struct Due {
    pub(super) quiet: bool,
    pub(super) started: bool,
    pub(super) pending: bool,
    pub(super) flushing: u8,
    pub(super) refining: u8,
    pub(super) wants_keyframe: bool,
    pub(super) last_change: Instant,
    pub(super) last_sent: Instant,
}

/// True if a video layer is due for a picture at `now`.
///
/// A hidden layer, or a masked layer with no tiles showing video (`quiet`),
/// stays on the resting cadence ([`REFRESH`] catch-up, [`REFINE`] sharpening,
/// or [`AWAKE`] keep-alive) once started rather than encoding every changed
/// frame.
pub(super) fn picture_due(state: Due, now: Instant) -> bool {
    if state.quiet && state.started {
        refresh_due(state.last_change, state.pending, now)
            || state.refining > 0
            || now.saturating_duration_since(state.last_sent) >= AWAKE
    } else {
        state.pending || flush_due(state.last_change, state.flushing, now) || state.wants_keyframe
    }
}

/// Whether a layer's picture is still to send after one was asked of its
/// encoder: until the layer has `started`, and while a picture that
/// `was_pending` brought no frame (`emitted`).
pub(super) fn pending_after(started: bool, was_pending: bool, emitted: bool) -> bool {
    !started || was_pending && !emitted
}

/// True if a shown layer whose area last changed at `last_change` is due to
/// emit a trailing flush picture now.
pub(super) fn flush_due(last_change: Instant, flushing: u8, now: Instant) -> bool {
    flushing > 0 && now.saturating_duration_since(last_change) >= FLUSH_AFTER
}

/// True if a hidden layer whose area last changed at `last_change` takes a
/// picture now, to stay up to date for the next motion.
pub(super) fn refresh_due(last_change: Instant, pending: bool, now: Instant) -> bool {
    pending && now.saturating_duration_since(last_change) >= REFRESH
}

impl ReceiverVideo {
    /// True while the receiver shows the video layer, over the exact
    /// picture: from when it starts until it rests.
    pub fn shown(&self) -> bool {
        self.starting.is_some() || self.layer.as_ref().is_some_and(|l| !l.hidden)
    }

    /// Where the video shows on the screen now: the whole layer, or the
    /// tiles that show it for a receiver that takes masks; none while it
    /// rests hidden.
    pub fn shown_areas(&self) -> Vec<Rect> {
        let Some(layer) = self.layer.as_ref().filter(|l| l.started && !l.hidden) else {
            return Vec::new();
        };
        match &layer.tiles {
            None => vec![layer.area],
            Some(tiles) => tiles
                .shown_rects()
                .map(|r| Rect::new(r.x + layer.area.x, r.y + layer.area.y, r.w, r.h))
                .collect(),
        }
    }
}

/// Says where a video plays, or that it stopped.
pub fn report(area: Option<Rect>, program: &str) {
    match area {
        Some(r) => say!(
            program,
            "a video plays at {},{} ({}x{}): sent as video to receivers that decode it",
            r.x,
            r.y,
            r.w,
            r.h
        ),
        None => say!(
            program,
            "the video stopped; its area is sent losslessly again"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_that_brought_no_frame_stays_pending() {
        // Not started: pending until its key frame went.
        assert!(pending_after(false, true, false));
        // The encoder gave a frame for the picture that was pending.
        assert!(!pending_after(true, true, true));
        // The encoder gave none: the picture is still to send.
        assert!(pending_after(true, true, false));
        // A trailing picture, with nothing pending, leaves nothing pending.
        assert!(!pending_after(true, false, false));
        assert!(!pending_after(true, false, true));
    }

    #[test]
    fn an_area_rests_once_still_and_its_last_pictures_sent() {
        let start = Instant::now();
        assert!(!resting(
            start,
            false,
            0,
            start + Duration::from_millis(100)
        ));
        assert!(resting(start, false, 0, start + STILL));
        // A picture still to send, or the trailing ones: not yet.
        assert!(!resting(start, true, 0, start + STILL * 5));
        assert!(!resting(start, false, 1, start + STILL * 5));
    }

    #[test]
    fn a_hidden_layer_catches_up_once_what_changed_is_still() {
        let start = Instant::now();
        // Still changing, or nothing changed: no picture.
        assert!(!refresh_due(
            start,
            true,
            start + Duration::from_millis(100)
        ));
        assert!(!refresh_due(start, false, start + REFRESH * 5));
        // Still since: one picture, unseen, of the screen as it is.
        assert!(refresh_due(start, true, start + REFRESH));
    }

    #[test]
    fn an_empty_masked_layer_rests_once_started_and_wakes_immediately_when_shown() {
        let start = Instant::now();
        let active_change = Due {
            quiet: true,
            started: true,
            pending: true,
            flushing: 2,
            refining: 0,
            wants_keyframe: false,
            last_change: start,
            last_sent: start,
        };
        // Continuous small changes while no tiles show video do not trigger
        // per-frame encoding.
        assert!(!picture_due(
            active_change,
            start + Duration::from_millis(50)
        ));
        // Once still for REFRESH, one catch-up picture is due.
        assert!(picture_due(active_change, start + REFRESH));
        // Even with nothing pending, AWAKE keeps the encoder and decoder warm.
        assert!(picture_due(
            Due {
                pending: false,
                flushing: 0,
                ..active_change
            },
            start + AWAKE
        ));
        // Before the first key frame, a quiet layer still encodes so it starts.
        assert!(picture_due(
            Due {
                started: false,
                ..active_change
            },
            start + Duration::from_millis(16)
        ));
        // As soon as any tile shows video (`quiet: false`), encoding resumes at once.
        assert!(picture_due(
            Due {
                quiet: false,
                ..active_change
            },
            start + Duration::from_millis(16)
        ));
    }

    #[test]
    fn trailing_flush_waits_for_motion_to_pause() {
        let start = Instant::now();
        let after_real_frame = Due {
            quiet: false,
            started: true,
            pending: false,
            flushing: 2,
            refining: 0,
            wants_keyframe: false,
            last_change: start,
            last_sent: start,
        };
        // During active 24-60 fps video, no duplicate flush frame is due
        // between real screen changes.
        for ms in [13, 26, 33, 42, 59] {
            assert!(
                !picture_due(after_real_frame, start + Duration::from_millis(ms)),
                "unexpected flush at {ms} ms"
            );
        }
        // Once motion pauses for FLUSH_AFTER, trailing flush frames emit.
        assert!(picture_due(after_real_frame, start + FLUSH_AFTER));
        assert!(picture_due(
            after_real_frame,
            start + FLUSH_AFTER + Duration::from_millis(15)
        ));
        // Once flushing reaches zero, no further frames are due while still.
        assert!(!picture_due(
            Due {
                flushing: 0,
                ..after_real_frame
            },
            start + FLUSH_AFTER
        ));
        // New changes and keyframe requests are never delayed.
        assert!(picture_due(
            Due {
                pending: true,
                ..after_real_frame
            },
            start + Duration::from_millis(1)
        ));
        assert!(picture_due(
            Due {
                wants_keyframe: true,
                ..after_real_frame
            },
            start + Duration::from_millis(1)
        ));
    }
}
