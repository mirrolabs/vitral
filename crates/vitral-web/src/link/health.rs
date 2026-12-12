// SPDX-License-Identifier: AGPL-3.0-only
//! The notes of [`crate::health`] sent to the sender as reports, once a
//! frame is applied and where the sender takes them.

use std::cell::RefCell;
use std::rc::Weak;

use vitral_proto::{caps, Message};
use wasm_bindgen::{closure::Closure, JsCast};

use super::Connection;
use crate::bridge;
use crate::health::TICK_MS;
use crate::socket::Target;

pub(crate) use crate::health::Health;

/// Runs the page's own timer every [`TICK_MS`] for as long as the link
/// lives: a page the browser stopped shows as a late timer; a link stuck
/// while the page ran ([`Health::stalled`]) gets a new link beside it over
/// WebTransport ([`crate::standby`]), and is opened again over a WebSocket;
/// a link through the network gives way to a USB link that answers
/// ([`super::route::try_usb`]).
pub(super) fn watch(conn: Weak<RefCell<Connection>>) {
    let Some(alive) = conn.upgrade() else {
        return;
    };
    let (stuck, beside) = {
        let mut c = alive.borrow_mut();
        let now = bridge::now();
        c.health.tick(now);
        // What the link brought counts from when it was read, whatever was
        // done with it since.
        let reads = c.socket.as_ref().and_then(|s| s.reads());
        if let Some(r) = reads {
            c.health.read(r.last_read);
        }
        // A sender that waits for acknowledgements gets the latest again.
        if matches!(c.stage, super::Stage::Ready(_)) {
            let arrived = c.health.last_arrived();
            if let Some((output, seq, sent_us)) = c.health.again.due(now, arrived) {
                c.send(&[Message::Ack {
                    output,
                    seq,
                    sent_us,
                }]);
            }
        }
        let said = reads_said(reads, now);
        if let Some(line) = c.pace.note(now, &said) {
            c.health.notes.push(line);
        }
        // A link that shows the screen and brought nothing for a while,
        // though the page ran: a new link at once, saying what this side
        // was doing. The old link is kept, and read, beside a new link
        // until one of the two answers.
        let beside = matches!(c.target, Target::WebTransport(..));
        let mid = c.mid_message();
        c.health.mid_message(mid);
        let stuck = c.standby.is_none()
            && matches!(c.stage, super::Stage::Ready(_))
            && c.health.stalled(now, beside);
        if stuck {
            let line = c.state_line(now, &said);
            let detail = c.transport_line(reads);
            c.health.notes.push(line);
            c.health.notes.push(detail);
            if !beside {
                c.health.restart();
            }
        }
        (stuck, beside)
    };
    if stuck && beside {
        super::standby::open(&alive);
    } else if stuck {
        super::resume(&alive);
    } else {
        super::standby::tick(&alive);
        // Through the network, a USB link is tried now and then.
        super::route::try_usb(&alive);
    }
    drop(alive);
    let next = Closure::once_into_js(move || watch(conn));
    bridge::set_timeout(next.unchecked_ref(), TICK_MS);
}

/// How the link was read: `reads`, the chunks read and when the last was,
/// where the link counts them.
fn reads_said(reads: Option<crate::socket::ReadStats>, now: f64) -> String {
    match reads {
        Some(r) => format!(
            "{:.0} reads, the last {:.0} ms ago",
            r.chunks,
            now - r.last_read
        ),
        None => "reads not counted".to_owned(),
    }
}

impl Connection {
    fn mid_message(&self) -> bool {
        match &self.stage {
            super::Stage::Ready(session) => session.opener.is_mid_message(),
            _ => false,
        }
    }

    fn transport_line(&self, reads: Option<crate::socket::ReadStats>) -> String {
        crate::health::transport_detail(
            self.health.last_ack,
            self.mid_message(),
            reads.map(|r| r.pending_bytes),
            reads.map(|r| r.writes_pending),
            reads.map(|r| (r.writes_queued, r.write_batches)),
        )
    }

    /// What the link side does at `now`, for the sender's log.
    fn state_line(&self, now: f64, reads: &str) -> String {
        let s = self.pace.state(now);
        format!(
            "vitral: link side: {reads}; {} messages to apply{}; {:.1} s waited for video \
             pictures; decoder queue up to {}, behind {} times; {} pixels for the page to draw",
            self.backlog.len(),
            if s.waiting {
                ", a video picture awaited"
            } else {
                ""
            },
            s.waited_ms / 1000.0,
            s.queue,
            s.behind,
            s.in_page,
        )
    }

    /// What the link side does now, for tests ([`crate::page`]'s
    /// `linkState`): reads, msSinceRead, backlog, waiting, waitedMs,
    /// queue, behind, inPage, pendingBytes, writesPending, lastAck,
    /// midMessage, pictures, dropped, film, filmDelayMs, filmEntered,
    /// filmFrames, filmLeft ([`Connection::film_state`]).
    pub(super) fn link_state(&self) -> wasm_bindgen::JsValue {
        let now = bridge::now();
        let s = self.pace.state(now);
        let reads = self.socket.as_ref().and_then(|s| s.reads());
        let object = js_sys::Object::new();
        let (film, delay, entered, frames, left) = self.film_state();
        let fields: [(&str, wasm_bindgen::JsValue); 19] = [
            ("reads", reads.map_or(0.0, |r| r.chunks).into()),
            (
                "msSinceRead",
                reads.map_or(-1.0, |r| now - r.last_read).into(),
            ),
            ("backlog", (self.backlog.len() as f64).into()),
            ("waiting", s.waiting.into()),
            ("waitedMs", s.waited_ms.into()),
            ("queue", s.queue.into()),
            ("behind", s.behind.into()),
            ("inPage", (s.in_page as f64).into()),
            (
                "pendingBytes",
                reads.map_or(-1.0, |r| r.pending_bytes).into(),
            ),
            (
                "writesPending",
                reads.map_or(-1.0, |r| r.writes_pending).into(),
            ),
            (
                "lastAck",
                self.health.last_ack.map_or(-1.0, |seq| seq as f64).into(),
            ),
            ("midMessage", self.mid_message().into()),
            ("pictures", (s.pictures as f64).into()),
            ("dropped", (s.dropped as f64).into()),
            ("film", film.into()),
            ("filmDelayMs", delay.into()),
            ("filmEntered", entered.into()),
            ("filmFrames", (frames as f64).into()),
            ("filmLeft", left.into()),
        ];
        for (name, value) in fields {
            let _ = js_sys::Reflect::set(&object, &name.into(), &value);
        }
        object.into()
    }

    /// Notes a frame applied, and sends the sender the notes not sent yet.
    pub(super) fn frame_applied(&mut self) {
        let waiting = self.waiting.is_some();
        self.health
            .applied(bridge::now(), self.backlog.len(), waiting);
        // The decoders' notes go to the sender's log too.
        self.health.notes.extend(crate::video::notes());
        self.send_notes();
    }

    /// Sends the sender the notes not sent yet, where it takes reports.
    pub(super) fn send_notes(&mut self) {
        if !self.health.taken || self.health.notes.is_empty() {
            return;
        }
        let reports: Vec<Message> = std::mem::take(&mut self.health.notes)
            .into_iter()
            .map(|mut text| {
                // Within the bounds of a report, cut at a character.
                while text.len() > vitral_proto::MAX_TEXT {
                    text.pop();
                }
                Message::Report { text }
            })
            .collect();
        self.send(&reports);
    }

    /// Whether the sender takes reports and checks, from the features agreed.
    pub(super) fn reports_taken(&mut self, negotiated: u32) {
        self.health.taken = negotiated & caps::REPORT != 0;
        let checks = negotiated & caps::CHECK != 0;
        self.health.checks.start(checks, bridge::now());
    }
}
