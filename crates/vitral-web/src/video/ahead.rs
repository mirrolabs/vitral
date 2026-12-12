// SPDX-License-Identifier: AGPL-3.0-only
//! The frames of a film given to their decoder ahead of their time, so
//! that each picture is ready when its frame is applied.
//!
//! Outside film mode a frame is given to the decoder as it is applied, and
//! what follows waits for its picture: a decoder that takes longer than the
//! time between two frames then shows fewer pictures than the film has. In
//! film mode the frames wait for their time anyway ([`crate::playout`]), so
//! the decoder is given each frame as long before the frame is due as the
//! decoder takes ([`crate::film::Film::lead_ms`]), at most [`AHEAD_MOST`]
//! of them: a decoder's pictures are its own buffers,
//! and one left without buffers stops.
//!
//! A picture handed over before its frame is applied is kept
//! ([`Ahead::early`]) and goes to the page with the exact pixels of its
//! frame's commit, as any other. Only frames whose handling depends on
//! nothing received before them and not applied yet are given ahead: the
//! frames of a layer drawn straight, behind messages that only change
//! pixels ([`plain`]). A message that makes, places, masks or scales a
//! layer ends the look ahead until it is applied, so the frame a mask
//! counts from ([`crate::framed_mask::Need`]) is the next one applied.

use std::collections::VecDeque;

use vitral_proto::Message;
use wasm_bindgen::JsValue;

use super::close;
use crate::bridge;
use crate::link::Connection;

/// The most frames given to the decoders and not applied yet.
const AHEAD_MOST: usize = 3;

/// The frames of one video layer given ahead, and their pictures.
#[derive(Default)]
pub(crate) struct Ahead {
    /// The number of each message given ahead ([`crate::playout::Queue`])
    /// and the index of its frame, the oldest first.
    fed: VecDeque<(u64, u64)>,
    /// The pictures handed over whose frames are not applied yet, each
    /// with the index of its frame, the oldest first.
    early: VecDeque<(JsValue, u64)>,
    /// The frames below this index are applied.
    pub(super) applied: u64,
}

impl Ahead {
    /// The index of the frame of message `number`, if the decoder was
    /// given that message ahead; it counts as applied from now.
    pub(super) fn take_fed(&mut self, number: u64) -> Option<u64> {
        while self.fed.front().is_some_and(|&(n, _)| n < number) {
            self.fed.pop_front();
        }
        let &(n, index) = self.fed.front()?;
        if n != number {
            return None;
        }
        self.fed.pop_front();
        self.applied = index + 1;
        Some(index)
    }

    /// Keeps `picture`, of frame `index`, until that frame is applied.
    pub(super) fn early(&mut self, picture: JsValue, index: u64) {
        self.early.push_back((picture, index));
        while self.early.len() > AHEAD_MOST + 1 {
            if let Some((older, _)) = self.early.pop_front() {
                close(&older);
            }
        }
    }

    /// The newest picture kept of frame `index` or of an older one; the
    /// older ones are closed.
    fn take_early(&mut self, index: u64) -> Option<(JsValue, u64)> {
        let mut newest = None;
        while self.early.front().is_some_and(|p| p.1 <= index) {
            if let Some((older, _)) = std::mem::replace(&mut newest, self.early.pop_front()) {
                close(&older);
            }
        }
        newest
    }

    /// Forgets what was given ahead, and closes the pictures kept: the
    /// decoder starts again, or the layer ends.
    pub(super) fn clear(&mut self) {
        self.fed.clear();
        for (picture, _) in self.early.drain(..) {
            close(&picture);
        }
    }
}

/// True for a message that only changes pixels, the cursor or the caret:
/// a video frame behind it is handled the same before or after it.
fn plain(msg: &Message) -> bool {
    matches!(
        msg,
        Message::Commit { .. }
            | Message::LayerUpdate { .. }
            | Message::LayerCopy { .. }
            | Message::LayerBlend { .. }
            | Message::TileKeep { .. }
            | Message::TileDraw { .. }
            | Message::CursorImage { .. }
            | Message::CursorDensity { .. }
            | Message::CursorShape { .. }
            | Message::Caret { .. }
    )
}

impl Connection {
    /// Gives the decoders the video frames of `backlog`, the messages not
    /// applied yet, that are due within the time their decoder takes; a
    /// timer gives them the next ones.
    pub(crate) fn feed_ahead(&mut self, backlog: &[Message]) {
        if !self.film.mode.on() {
            return;
        }
        let (now, lead) = (bridge::now(), self.film.mode.lead_ms());
        let first = self.film.queue.next();
        let from = self.film.fed_through.max(first);
        let mut ahead: usize = self.videos.values().map(|v| v.ahead.fed.len()).sum();
        for (msg, number) in backlog.iter().zip(first..).skip((from - first) as usize) {
            let Some(due) = self.film.queue.due(number) else {
                break;
            };
            if due - now > lead {
                self.film_wake(due - lead);
                break;
            }
            match msg {
                Message::VideoFrame {
                    layer,
                    keyframe,
                    data,
                } => {
                    if ahead >= AHEAD_MOST || !self.feed(number, *layer, *keyframe, data) {
                        break;
                    }
                    ahead += 1;
                }
                msg if plain(msg) => {}
                _ => break,
            }
            self.film.fed_through = number + 1;
        }
    }

    /// Gives the decoder of `layer` the frame of message `number` ahead.
    /// Returns false if the frame must be given as it is applied: its layer
    /// is not drawn straight, shows no picture yet or waits for a key
    /// frame, or the decoder did not take it.
    fn feed(&mut self, number: u64, layer: u32, keyframe: bool, data: &[u8]) -> bool {
        let straight = self.straight(layer).is_some() && !self.receiver.video_hidden(layer);
        let Some(video) = self.videos.get_mut(&layer) else {
            return false;
        };
        if !straight || video.stale || !video.has_picture || video.holds || video.needs_keyframe {
            return false;
        }
        let given = video.decoder.decode(keyframe, data);
        self.pace.queue(video.decoder.take_peak());
        if given < 0.0 {
            return false;
        }
        let (index, _) = video.frames.gave(given);
        video.ahead.fed.push_back((number, index));
        true
    }

    /// Frame `index` of `layer`, given to its decoder ahead, is applied:
    /// its picture goes with its commit if the decoder handed it over, and
    /// is waited for otherwise.
    pub(super) fn fed_frame(&mut self, layer: u32, index: u64) {
        let Some(video) = self.videos.get_mut(&layer) else {
            return;
        };
        if let Some((picture, of)) = video.ahead.take_early(index) {
            self.picture_ready(layer, picture, of);
            if of >= index {
                self.film.catching_up = false;
                return;
            }
        }
        self.await_picture(layer, Some(index));
    }
}
