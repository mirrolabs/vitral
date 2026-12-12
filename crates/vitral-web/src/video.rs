// SPDX-License-Identifier: AGPL-3.0-only
//! Video layers in the browser, decoded by the browser's own decoders
//! (WebCodecs, through `www/video.js`).
//!
//! A video layer that nothing covers ([`Receiver::video_uncovered`]) is
//! drawn straight: each decoded picture goes, as the decoder hands it over,
//! to the page, which puts it in its place on the GPU ([`bridge::VIDEO`]);
//! the picture never leaves the GPU. The composed picture is drawn around
//! it, and the exact pixels of a frame wait for its picture: drawn before
//! it, they showed next to an older picture of the video, which on a
//! decoder slow at times (a tablet's, 120 ms now and then) showed parts of
//! the screen out of place while something moved. The wait is for the picture
//! of that frame, or of a later one: a decoder that holds a frame back
//! hands over the picture of the frame before, which ends no wait
//! ([`crate::frames`]). A decoder that misses [`MISSED_AT_MOST`] pictures in a row,
//! or holds each frame until the next, is not waited for any more. The
//! picture and the exact pixels of its frame's commit go to the page in one
//! message, which the page applies before it presents. A page that has not
//! shown the last picture is handed the next only once it has, the newest
//! in place of any that waited ([`crate::pace`]).
//!
//! While a film plays, its frames wait for their time ([`crate::playout`])
//! and are given to the decoder shortly before it ([`ahead`]), so that each
//! picture is ready when its frame is applied.
//!
//! A covered layer's pictures go through the receiver core instead. After
//! such a video frame the link side waits for the decoded picture before
//! applying the messages that follow, so the picture is shown with the
//! commit that follows its frame, like any other update (specification,
//! section 5.14). A decoder that does not answer within [`DECODE_WAIT_MS`]
//! is not waited for longer: its picture then shows with a later commit.
//!
//! [`Receiver::video_uncovered`]: vitral_receiver_core::Receiver::video_uncovered

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use vitral_proto::{Chroma, Codec, Rect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

mod ahead;
mod failures;
mod js;
mod own_commit;

use crate::bridge;
use crate::convert;
use crate::frames::Frames;
use crate::link::Connection;
use js::{probe_codecs, take_notes, VideoLayer};

/// How long the link side waits for a decoded picture.
const DECODE_WAIT_MS: i32 = 250;
/// Pictures a decoder drawn straight may miss in a row before nothing waits
/// for it: one that holds pictures back would hold the screen too.
const MISSED_AT_MOST: u32 = 3;

/// What the decoders said since last asked: their codec and settings, their
/// first picture, how long they take, and what went wrong.
pub fn notes() -> Vec<String> {
    take_notes().iter().filter_map(|n| n.as_string()).collect()
}

/// Finds the codecs the browser decodes, then calls `then` with their
/// capability bits; zero where the browser has no decoder.
pub fn probe(then: impl FnOnce(u32) + 'static) {
    let callback = Closure::once_into_js(move |bits: u32| then(crate::decoder_caps::caps(bits)));
    probe_codecs(callback.unchecked_ref());
}

/// The decoder of one video layer.
pub struct Video {
    serial: u64,
    decoder: VideoLayer,
    /// Frames are skipped until a key frame: after an error of the decoder.
    needs_keyframe: bool,
    /// True once the decoder has handed over at least one picture.
    pub(crate) has_picture: bool,
    /// Hidden, or shown again and given no frame since: what the decoder
    /// hands over now is older than the picture shown, and is not shown.
    pub(crate) stale: bool,
    /// Its frames, numbered, the frame of the picture on screen, and the
    /// frame each tile's picture must come from at least.
    pub(crate) frames: Frames,
    /// Pictures it did not hand over within [`DECODE_WAIT_MS`], in a row.
    missed: u32,
    /// It hands a frame's picture over only once given the next frame:
    /// nothing waits for its pictures.
    holds: bool,
    /// Its frames given ahead of their time, in film mode ([`ahead`]).
    ahead: ahead::Ahead,
    _on_picture: Closure<dyn FnMut(JsValue)>,
    _on_error: Closure<dyn FnMut(String)>,
}

impl Video {
    /// Reconfigures the decoder for a new coded resolution; waits for a key frame.
    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        self.needs_keyframe = true;
        self.ahead.clear();
        self.decoder.resize(width, height);
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        self.ahead.clear();
        self.decoder.close();
    }
}

/// Runs `f` on the link side when it is free: now, or right after the code
/// that holds it.
pub(crate) fn later(conn: &Weak<RefCell<Connection>>, f: impl FnOnce(&mut Connection) + 'static) {
    let Some(conn) = conn.upgrade() else {
        return;
    };
    let Ok(mut c) = conn.try_borrow_mut() else {
        bridge::soon(move || f(&mut conn.borrow_mut()));
        return;
    };
    f(&mut c);
}

impl Connection {
    pub(crate) fn video_created(
        &mut self,
        layer: u32,
        codec: Codec,
        chroma: Chroma,
        width: u32,
        height: u32,
    ) {
        self.decoded += 1;
        let serial = self.decoded;
        let on_picture = {
            let this = self.this.clone();
            Closure::<dyn FnMut(JsValue)>::new(move |frame: JsValue| {
                later(&this, move |c| c.video_out(layer, serial, frame));
            })
        };
        let on_error = {
            let this = self.this.clone();
            Closure::<dyn FnMut(String)>::new(move |error: String| {
                later(&this, move |c| {
                    if error.starts_with("fell behind") {
                        c.pace.behind(0);
                    }
                    c.video_failed(layer, serial);
                });
            })
        };
        let decoder = VideoLayer::new(
            codec as u8,
            chroma == Chroma::Yuv444,
            width,
            height,
            on_picture.as_ref().unchecked_ref(),
            on_error.as_ref().unchecked_ref(),
        );
        let video = Video {
            serial,
            decoder,
            needs_keyframe: false,
            has_picture: false,
            stale: false,
            frames: Frames::default(),
            missed: 0,
            holds: false,
            ahead: Default::default(),
            _on_picture: on_picture,
            _on_error: on_error,
        };
        let unusable = video.decoder.unusable();
        self.videos.insert(layer, video);
        if unusable {
            self.give_up_444();
        }
    }

    pub(crate) fn video_destroyed(&mut self, layer: u32) {
        self.videos.remove(&layer);
        if let Some((picture, _)) = self.held_pictures.remove(&layer) {
            close(&picture);
        }
        if self.waiting.is_some_and(|(l, _)| l == layer) {
            self.stop_waiting();
        }
    }

    /// Notes the mask in force for `layer`, or that it hid, for the frames
    /// its tiles need ([`crate::framed_mask::Need`]): after each message
    /// that sets its mask or places it.
    pub(crate) fn sync_need(&mut self, layer: u32) {
        let Some(video) = self.videos.get_mut(&layer) else {
            return;
        };
        if self.receiver.video_hidden(layer) {
            video.frames.hid();
            return;
        }
        let mask = self
            .receiver
            .video_mask(layer)
            .map(|(t, c, r, b)| (t, c, r, b.to_vec()));
        video.frames.need.mask(mask.as_ref(), video.frames.next);
    }

    /// Hands a frame to its decoder, unless the decoder was given it ahead
    /// ([`ahead`]), and waits for the picture.
    pub(crate) fn video_frame(&mut self, layer: u32, keyframe: bool, data: &[u8]) {
        let Some(video) = self.videos.get_mut(&layer) else {
            return;
        };
        if let Some(index) = video.ahead.take_fed(self.film.applying) {
            self.decoded += 1;
            self.fed_frame(layer, index);
            return;
        }
        if video.needs_keyframe && !keyframe {
            return;
        }
        video.needs_keyframe = false;
        if self.receiver.video_hidden(layer) {
            video.stale = true;
        } else if video.stale {
            // Shown again: its first frame since, and what follows, show.
            video.stale = false;
            video.decoder.show_from_now();
        }
        let given = video.decoder.decode(keyframe, data);
        self.pace.queue(video.decoder.take_peak());
        let index = (given >= 0.0).then(|| {
            let (index, inside) = video.frames.gave(given);
            video.ahead.applied = index + 1;
            self.pace.depth(inside);
            index
        });
        self.decoded += 1;
        self.await_picture(layer, index);
    }

    /// Makes the messages that follow wait for the picture of frame `index`
    /// of `layer`, just applied, where the screen must change whole; `None`
    /// for a frame the decoder did not take.
    fn await_picture(&mut self, layer: u32, index: Option<u64>) {
        let Some(video) = self.videos.get(&layer) else {
            return;
        };
        let (missed, holds, inside) = (video.missed, video.holds, video.frames.inside());
        let current = self
            .receiver
            .video_mask(layer)
            .map(|(t, c, r, b)| (t, c, r, b.to_vec()));
        let shown = crate::framed_mask::any_shown(current.as_ref());
        let posted = self.masks.get(&layer).map(|m| m.3.as_slice());
        let grows = crate::framed_mask::adds(current.as_ref(), posted);
        // A frame the decoder did not take brings no picture to wait for;
        // nor does a decoder that holds each frame back until the next, or
        // one that missed twice as many in a row, even for tiles the video
        // newly shows: waiting 250 ms for each frame held a tablet's link
        // at 4 frames a second.
        let waits = !holds && (missed < MISSED_AT_MOST || (grows && missed < 2 * MISSED_AT_MOST));
        let Some(index) = index.filter(|_| waits || self.straight(layer).is_none()) else {
            return;
        };
        if self.receiver.video_hidden(layer) || !shown {
            // Hidden or masked to no tiles (only kept up to date): nothing
            // waits for it. Otherwise the frame's exact pixels wait for
            // its picture, so that the screen changes whole, never with
            // the video's picture of another moment beside them.
            return;
        }
        if self.skips_picture(layer, inside) {
            return;
        }
        self.waiting = Some((layer, index));
        self.pace.wait_began(bridge::now());
        let this = self.this.clone();
        let give_up = Closure::once_into_js(move || {
            later(&this, move |c| {
                if c.waiting == Some((layer, index)) {
                    // A picture the page is not ready for is no miss of
                    // the decoder's.
                    let came = c.held_pictures.get(&layer).is_some_and(|p| p.1 >= index);
                    if !came {
                        c.missed(layer, index);
                    }
                    c.stop_waiting();
                }
            });
        });
        bridge::set_timeout(give_up.unchecked_ref(), DECODE_WAIT_MS);
    }

    /// Where video layer `layer` is drawn straight, on the output shown.
    pub(crate) fn straight(&self, layer: u32) -> Option<Rect> {
        let (output, rect) = self.receiver.video_uncovered(layer)?;
        (Some(output) == self.output).then_some(rect)
    }

    /// A picture out of the decoder of `layer`: to the page as it is, where
    /// the layer is drawn straight; through the receiver core otherwise.
    fn video_out(&mut self, layer: u32, serial: u64, frame: JsValue) {
        let Some(video) = self.videos.get_mut(&layer) else {
            close(&frame);
            return;
        };
        if video.serial != serial {
            close(&frame);
            return;
        }
        if self.receiver.video_hidden(layer) || video.stale {
            // Decoded only to keep the decoder up to date, or older than
            // the picture shown: not shown, and not copied out of the GPU.
            close(&frame);
            return;
        }
        video.has_picture = true;
        // The frame it was decoded from: a picture of an older frame than
        // the one waited for does not end the wait, and opens no tile a
        // later mask added.
        let timestamp = js_sys::Reflect::get(&frame, &"timestamp".into())
            .ok()
            .and_then(|t| t.as_f64());
        let index = video.frames.out(timestamp);
        self.film.mode.decoded(video.decoder.took());
        if index >= video.ahead.applied {
            // Of a frame given ahead and not applied yet: with its commit.
            video.ahead.early(frame, index);
            return;
        }
        self.picture_ready(layer, frame, index);
    }

    /// Takes the picture of frame `index` of `layer`, which is applied.
    fn picture_ready(&mut self, layer: u32, frame: JsValue, index: u64) {
        if let Some(r) = self.straight(layer) {
            if let Some(was) = self.direct.insert(layer, r) {
                if was != r {
                    if let Some(output) = self.output {
                        self.draw_outside_videos(output, was);
                    }
                }
            }
            // It goes to the page with the exact pixels of its frame's
            // commit, in one message ([`Connection::draw`]).
            if let Some((older, _)) = self.held_pictures.insert(layer, (frame, index)) {
                close(&older);
                self.pace.dropped();
            }
            self.picture_came(layer, index);
            return;
        }
        let Some(video) = self.videos.get_mut(&layer) else {
            close(&frame);
            return;
        };
        video.frames.on_screen = Some(index);
        let rgba = video.decoder.picture(&frame).to_vec();
        self.video_picture(layer, &rgba);
        self.picture_came(layer, index);
    }

    /// The picture of frame `index` of `layer` came: what waited for it, or
    /// for an older one, goes on, drawn with it; and what did not wait is
    /// drawn with it now. A picture the page cannot take yet, its last one
    /// not shown, ends no wait: the exact pixels of its frame would go
    /// without it ([`Self::picture_shown_by_page`]).
    fn picture_came(&mut self, layer: u32, index: u64) {
        if !self.pace.video_may_go(layer) {
            return;
        }
        if self
            .waiting
            .is_some_and(|(l, need)| l == layer && index >= need)
        {
            if let Some(video) = self.videos.get_mut(&layer) {
                video.missed = 0;
            }
            self.stop_waiting();
        } else if self.waiting.is_none() {
            self.draw();
        }
    }

    /// Hands the page the decoded pictures that wait for it, each of a
    /// layer still drawn straight, with its mask; a picture whose layer's
    /// last one the page has not shown yet goes on waiting, so that a page
    /// behind never holds more than two of the decoder's pictures
    /// ([`crate::pace`]).
    pub(crate) fn show_held(&mut self) {
        let layers: Vec<u32> = self.held_pictures.keys().copied().collect();
        for layer in layers {
            if !self.pace.video_may_go(layer) {
                continue;
            }
            let Some((frame, index)) = self.held_pictures.remove(&layer) else {
                continue;
            };
            match self.straight(layer) {
                Some(r) if self.videos.contains_key(&layer) => {
                    self.show_straight(layer, r, frame, index)
                }
                _ => close(&frame),
            }
        }
    }

    /// Hands the page the picture of frame `index` of `layer`, drawn
    /// straight at `r`.
    fn show_straight(&mut self, layer: u32, r: Rect, frame: JsValue, index: u64) {
        if let Some(video) = self.videos.get_mut(&layer) {
            video.frames.on_screen = Some(index);
        }
        // The picture goes before the mask that opens tiles on it, in the
        // same message: no tile shows an older picture for a paint.
        self.pace.video_posted(layer);
        let args = [
            layer.into(),
            r.x.into(),
            r.y.into(),
            r.w.into(),
            r.h.into(),
            frame.clone(),
        ];
        self.post(bridge::VIDEO, &args, Some(&frame));
        self.post_mask(layer);
        self.note_reveal_paint(r);
        self.maybe_reveal();
    }

    /// The page showed a picture of `layer`: the one that waited goes, with
    /// what waits to be drawn.
    pub(crate) fn picture_shown_by_page(&mut self, layer: u32) {
        self.pace.video_shown(layer);
        if let Some(&(_, index)) = self.held_pictures.get(&layer) {
            self.picture_came(layer, index);
        }
    }

    /// A decoded picture, as RGBA of the layer's size.
    fn video_picture(&mut self, layer: u32, rgba: &[u8]) {
        let mut pixels = std::mem::take(&mut self.scratch);
        convert::from_rgba(rgba, &mut pixels);
        // The layer may be gone since; then the picture is not needed.
        let _ = self.receiver.set_video_picture(layer, &pixels);
        self.scratch = pixels;
    }

    /// Goes on with the messages that waited for a picture.
    fn stop_waiting(&mut self) {
        self.waiting = None;
        self.pace.wait_ended(bridge::now());
        self.resume();
    }
}

pub(crate) use crate::bridge::close_frame as close;

/// Keeps a weak handle on the link side in it, for the decoders' callbacks.
pub fn set_this(conn: &Rc<RefCell<Connection>>) {
    conn.borrow_mut().this = Rc::downgrade(conn);
}
