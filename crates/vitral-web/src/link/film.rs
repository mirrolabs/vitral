// SPDX-License-Identifier: AGPL-3.0-only
//! Film mode on the link side: the frames of a film wait for their time
//! ([`crate::film`], [`crate::playout`]), and are acknowledged as they
//! arrive.
//!
//! - **Acknowledgements.** A frame that waits is acknowledged when its
//!   `Commit` arrives, not when it is shown (spec §5.12): the sender reads
//!   the time to the acknowledgement as the link's round trip, and would
//!   take the buffer for a crowded link, with fewer frames in flight and a
//!   lower bit rate. While the link side applies frames later than they are
//!   due ([`ACK_LATE_MS`]), as a decoder too slow for the film makes it,
//!   frames are acknowledged once applied again, so the sender slows down.
//! - **Leaving.** On input of this device, or when the computer's cursor
//!   or text cursor moves, the frames that wait are all released. The link side then catches up: it applies them in one turn
//!   and waits only for the picture of the newest video frame, which shows
//!   with the exact pixels of its own frame, the pictures between closed
//!   unseen ([`Connection::skips_picture`]).
//! - **Falling behind.** In or out of film mode, the link side skips a
//!   video frame's picture the same way while [`BEHIND_FRAMES`] later
//!   frames of that video could be applied: every picture takes the page a
//!   frame of its screen to show, so a link side that fell behind, as
//!   after a pause of the link, would otherwise stay as far behind for as
//!   long as the video plays.

use std::collections::HashMap;

use vitral_proto::Message;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use super::Connection;
use crate::bridge;
use crate::video::later;

/// How much later than due the link side may apply frames, in
/// milliseconds, and still acknowledge them as they arrive.
const ACK_LATE_MS: f64 = 50.0;
/// How much later than due the link side may apply frames, in
/// milliseconds, before film mode ends: the device does not keep up.
const BEHIND_MS: f64 = 250.0;
/// Frames a decoder holds past which the link side waits for a picture
/// while it catches up: `www/video.js` takes a decoder with 8 frames
/// waiting for one that fell behind.
const CATCH_UP_INSIDE: usize = 4;
/// Later frames of a video that could be applied now from which a frame's
/// picture is skipped. One is usual where the decoder takes longer than
/// the time between two frames.
const BEHIND_FRAMES: usize = 2;
/// How often the sender's log is told that a film plays, at most.
const NOTE_EVERY_MS: f64 = 30_000.0;

/// The film mode of one link.
#[derive(Default)]
pub(crate) struct Playing {
    pub(crate) mode: crate::film::Film,
    pub(crate) queue: crate::playout::Queue,
    /// The number of the message being applied ([`crate::playout::Queue`]).
    pub(crate) applying: u64,
    /// Every message below this number was looked at for the decoders
    /// ([`Connection::feed_ahead`]).
    pub(crate) fed_through: u64,
    /// Film mode ended with frames waiting: until all are applied, only
    /// the picture of the newest frame of a video is waited for.
    flushing: bool,
    /// The picture of the video frame last applied was skipped: nothing is
    /// drawn until a frame whose picture is waited for.
    pub(crate) catching_up: bool,
    /// When the timer set fires, if one is set.
    timer: Option<f64>,
    /// A video frame arrived since the last `Commit`.
    has_video: bool,
    /// The last frame acknowledged of each output.
    acked: HashMap<u16, u64>,
    /// Where the sender last said its cursor is, on the output shown.
    cursor: Option<(i32, i32)>,
    /// The frames to acknowledge once the record that brought them is
    /// read whole: output, frame and the frame's `sent_us`.
    to_acknowledge: Vec<(u16, u64, u64)>,
    noted_at: Option<f64>,
}

impl Playing {
    /// A film mode for a new link side, never entered if `disabled`.
    pub(crate) fn new(disabled: bool) -> Self {
        Playing {
            mode: crate::film::Film::new(disabled),
            ..Playing::default()
        }
    }
}

impl Connection {
    /// A new session begins: nothing waits, and no film plays.
    pub(super) fn film_reset(&mut self) {
        self.film.mode.leave("a new session");
        self.film.queue = Default::default();
        self.film.fed_through = 0;
        self.film.flushing = false;
        self.film.catching_up = false;
        self.film.has_video = false;
        self.film.acked.clear();
        self.film.to_acknowledge.clear();
    }

    /// Acknowledges the frames of a film that the record just read
    /// brought. The link cannot send while it reads a record.
    pub(super) fn film_acknowledge(&mut self) {
        for (output, seq, sent_us) in std::mem::take(&mut self.film.to_acknowledge) {
            self.acknowledge(output, seq, sent_us);
        }
    }

    /// `msg` arrived and is queued: it gets its number, and a `Commit` its
    /// due time in film mode, and its acknowledgement.
    pub(super) fn film_queued(&mut self, msg: &Message) {
        self.film.queue.queued();
        match *msg {
            Message::VideoFrame { .. } => self.film.has_video = true,
            // A text cursor that moved: typed at the computer.
            Message::Caret { .. } => {
                if self.film.mode.computer(bridge::now()) {
                    self.film_left();
                }
            }
            Message::Commit {
                output,
                seq,
                sent_us,
            } => {
                let now = bridge::now();
                let video = std::mem::take(&mut self.film.has_video);
                let was = self.film.mode.on();
                let due = self.film.mode.frame(now, sent_us, video);
                let late = self.film.queue.late_by(now);
                if due.is_some() && late > BEHIND_MS {
                    self.film.mode.leave("frames were applied later than due");
                }
                match due.filter(|_| self.film.mode.on()) {
                    Some(due) => {
                        self.film.queue.commit(due);
                        if late <= ACK_LATE_MS {
                            self.film.to_acknowledge.push((output, seq, sent_us));
                        }
                        if !was {
                            self.film_noted(now);
                        }
                    }
                    None if was => self.film_left(),
                    None => {}
                }
            }
            _ => {}
        }
    }

    /// Says in the sender's log that a film plays, now and then.
    fn film_noted(&mut self, now: f64) {
        if self
            .film
            .noted_at
            .is_some_and(|at| now - at < NOTE_EVERY_MS)
        {
            return;
        }
        self.film.noted_at = Some(now);
        self.health.notes.push(format!(
            "vitral: a film plays: its frames are shown a fixed delay after they were sent \
             (film mode began {} times; it last ended because: {})",
            self.film.mode.entered(),
            match self.film.mode.left() {
                "" => "never",
                why => why,
            },
        ));
    }

    /// This device sent input: film mode ends, and what waited goes now.
    pub(super) fn film_input(&mut self) {
        if self.film.mode.input(bridge::now()) {
            self.film_left();
            self.resume();
        }
    }

    /// The link closed: the frames of a film that wait are shown, the
    /// last of them once its picture is decoded ([`Self::film_drains`]).
    pub(super) fn film_closed(&mut self) {
        if self.film.mode.leave("the link closed") {
            self.film_left();
            self.resume();
        }
    }

    /// True while frames released when film mode ended are still to apply:
    /// those of a link that closed meanwhile are applied all the same.
    pub(super) fn film_drains(&self) -> bool {
        self.film.flushing
    }

    /// The sender said where its cursor is. Returns true if the cursor
    /// moved and film mode ends for it: the caller then applies what
    /// waited ([`Connection::resume`]), once the link may send.
    pub(super) fn film_cursor(&mut self) -> bool {
        let at = self.output.and_then(|o| self.receiver.cursor_at(o));
        if at == self.film.cursor {
            return false;
        }
        self.film.cursor = at;
        let left = self.film.mode.computer(bridge::now());
        if left {
            self.film_left();
        }
        left
    }

    /// Film mode ended: the frames that wait are released.
    fn film_left(&mut self) {
        self.film.queue.release();
        self.film.flushing = !self.backlog.is_empty();
    }

    /// Acknowledges frame `seq` of `output`, unless it was.
    pub(super) fn acknowledge(&mut self, output: u16, seq: u64, sent_us: u64) {
        if self.film.acked.get(&output).is_some_and(|&a| a >= seq) {
            return;
        }
        self.film.acked.insert(output, seq);
        self.health.last_ack = Some(seq);
        self.health
            .again
            .acknowledged((output, seq, sent_us), bridge::now());
        self.send(&[Message::Ack {
            output,
            seq,
            sent_us,
        }]);
    }

    /// True if the oldest message waits for its time; a timer then applies
    /// it. Before a message is applied.
    pub(super) fn film_waits(&mut self) -> bool {
        let now = bridge::now();
        match self.film.queue.wait(now) {
            Some(wait) => {
                self.film_wake(now + wait);
                true
            }
            None => {
                self.film.applying = self.film.queue.next();
                self.film.queue.applied();
                false
            }
        }
    }

    /// After the messages that could be applied were: the link side has
    /// caught up once none is left, and the decoders are given the frames
    /// due soon.
    pub(super) fn film_applied(&mut self) {
        if self.backlog.is_empty() {
            self.film.flushing = false;
            self.film.catching_up = false;
        }
        let mut backlog = std::mem::take(&mut self.backlog);
        self.feed_ahead(backlog.make_contiguous());
        self.backlog = backlog;
    }

    /// Applies what is due at `at`, on the browser's clock, and feeds the
    /// decoders then; an earlier timer already set does both.
    pub(crate) fn film_wake(&mut self, at: f64) {
        if self.film.timer.is_some_and(|set| set <= at + 1.0) {
            return;
        }
        self.film.timer = Some(at);
        let this = self.this.clone();
        let fire = Closure::once_into_js(move || {
            later(&this, move |c| {
                if c.film.timer == Some(at) {
                    c.film.timer = None;
                }
                c.resume();
            });
        });
        let wait = (at - bridge::now()).ceil().max(0.0);
        bridge::set_timeout(fire.unchecked_ref(), wait as i32);
    }

    /// True if nothing waits for the picture of the frame of `layer` being
    /// applied, of which the decoder holds `inside` frames. Its picture is
    /// skipped while [`BEHIND_FRAMES`] later frames of the layer could be
    /// applied now, or one after film mode ended: the picture of a later
    /// frame replaces it. A frame counts once its `Commit` arrived and its
    /// time came.
    pub(crate) fn skips_picture(&mut self, layer: u32, inside: usize) -> bool {
        let now = bridge::now();
        let queue = &self.film.queue;
        let whole = self
            .backlog
            .iter()
            .rposition(|m| matches!(m, Message::Commit { .. }))
            .map_or(0, |last| last + 1);
        let ready = self
            .backlog
            .iter()
            .take(whole)
            .zip(queue.next()..)
            .filter(|(m, _)| matches!(m, Message::VideoFrame { layer: l, .. } if *l == layer))
            .filter(|&(_, number)| queue.due(number).is_none_or(|due| due <= now))
            .count();
        let behind = ready >= BEHIND_FRAMES || (self.film.flushing && ready > 0);
        self.film.catching_up = behind && inside < CATCH_UP_INSIDE;
        self.film.catching_up
    }

    /// What film mode does now, for tests and the log: whether a film
    /// plays, the delay in milliseconds, how many times film mode began,
    /// the frames that wait, and why film mode last ended.
    pub(super) fn film_state(&self) -> (bool, f64, u32, usize, &'static str) {
        let mode = &self.film.mode;
        (
            mode.on(),
            mode.delay_ms(),
            mode.entered(),
            self.film.queue.frames(),
            mode.left(),
        )
    }
}
