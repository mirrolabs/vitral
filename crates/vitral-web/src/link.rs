// SPDX-License-Identifier: AGPL-3.0-only
//! The link side of the page: transport, secure session, and receiver core.
//! Runs in a Web Worker where available, exchanging [`crate::bridge`] messages
//! with the page and queuing stream messages behind in-flight video decodes.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::{Rc, Weak};

use js_sys::{Array, Uint8Array};
use vitral_proto::{caps, Message, Rect};
use vitral_receiver_core::{Event, Receiver};
use vitral_transport::handshake::{Handshake, Session, Status};
use vitral_transport::identity::{Identity, TrustStore};
use vitral_transport::secure::{Side, PREAMBLE};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::MessageEvent;

use crate::bridge::{self, Post};
use crate::socket::{Socket, Target};
use crate::video::Video;
use crate::{convert, status};

/// The mask last posted for a video drawn straight: tile side, columns,
/// rows and bits ([`crate::tile_holes::Shown`]).
pub(crate) type PostedMask = (u32, u32, u32, Vec<u8>);

enum Stage {
    Preamble,
    Handshaking(Box<Handshake>),
    Ready(Box<Session>),
    Closed,
}

/// The link side of one page.
pub struct Connection {
    /// This connection, for callbacks that come later.
    pub(crate) this: Weak<RefCell<Connection>>,
    post: Post,
    /// Where the link goes; and, if it is a WebTransport address, the
    /// WebSocket address to fall back to, if the page has one.
    target: Target,
    fallback: Option<Target>,
    /// The WebTransport routes to the computer, USB links first, and the
    /// tries of a USB link while linked through the network ([`route`]).
    routes: Option<crate::routes::Routes>,
    probe: route::Probe,
    /// Links that closed in a row before the sender's first record, and
    /// when the last link started ([`bridge::now`]).
    failed_links: u32,
    link_began: f64,
    /// True once a record arrived over the active transport.
    ever_connected: bool,
    /// Which link the callbacks of a socket belong to: those of a link the
    /// page dropped are ignored. Each link is numbered anew ([`open`]).
    generation: u64,
    minted: u64,
    /// A link opened beside the current one, which went silent, not taken
    /// yet ([`crate::standby`]).
    standby: Option<standby::Standby>,
    /// The last link ended for good: another tab took the screen, or a
    /// pairing was left unfinished. The user starts again.
    held: bool,
    /// Why the sender said it closes the link, if it did
    /// ([`vitral_proto::goodbye`]).
    goodbye: Option<u8>,
    /// This link showed a pairing code that has not been typed yet.
    showing_code: bool,
    /// This link's pairing failed after the sender could test a code, or
    /// was refused while pairing is paused ([`route`]).
    code_failed: bool,
    /// Pixels go to the page as RGBA for the 2D canvas, else as received.
    rgba: bool,
    /// Why the page draws with a 2D canvas, if it does.
    pub(crate) why_2d: String,
    identity: Identity,
    device: Device,
    trust: TrustStore,
    socket: Option<Socket>,
    stage: Stage,
    pub(crate) receiver: Receiver,
    /// The video codecs the browser decodes, as capability bits; which of
    /// the decoders (1) and the sound (2) are known; a greeting that waits
    /// for them ([`start`]).
    pub(crate) video_caps: u32,
    probed: u8,
    greet_waits: bool,
    pub(crate) videos: HashMap<u32, Video>,
    /// How far the page is behind, and the decoded pictures that wait for
    /// it, by layer; whether changes wait for it ([`crate::pace`]).
    pub(crate) pace: crate::pace::Pace,
    pub(crate) held_pictures: std::collections::BTreeMap<u32, (JsValue, u64)>,
    /// Messages of a frame were applied whose commit has not been: the
    /// page hears of them with the commit, whole ([`apply`]).
    pub(crate) in_frame: bool,
    /// What goes to the page at the end of this turn, in one message
    /// ([`outbox`]).
    outbox: outbox::Outbox,
    pub(crate) draw_waits: bool,
    /// The computer's sound ([`crate::audio`]).
    pub(crate) audio: crate::audio::Audio,
    /// The video layers drawn straight by the page, where they were last.
    pub(crate) direct: std::collections::BTreeMap<u32, Rect>,
    /// The masks the page was last told of the videos drawn straight
    /// ([`bridge::VIDEO_MASK`]).
    pub(crate) masks: std::collections::BTreeMap<u32, PostedMask>,
    /// Where the page was last told the cursor is drawn in the picture.
    pub(crate) cursor_at: Option<(i32, i32)>,
    /// Unreliable WebTransport cursor datagram opener.
    pub(crate) cursor_opener: vitral_transport::cursor_lane::CursorOpener,
    /// Messages received and not applied yet.
    backlog: VecDeque<Message>,
    /// The film mode of this link: when the messages of a film's frames
    /// may be applied ([`film`]).
    pub(crate) film: film::Playing,
    /// Pauses noted on this side, reported to the sender ([`health`]).
    pub(crate) health: health::Health,
    /// The steps of showing the screen ([`crate::startup`]).
    pub(crate) startup: crate::startup::Startup,
    /// The video frame whose picture the backlog waits for: its layer, and
    /// its index among the frames given to the layer's decoder.
    pub(crate) waiting: Option<(u32, u64)>,
    /// The decoded picture the messages that follow wait for the page to
    /// take ([`crate::page_wait`]).
    pub(crate) page_wait: crate::page_wait::PageWait,
    pub(crate) decoded: u64,
    pub(crate) output: Option<u16>,
    pub(crate) pending_output: Option<(u16, u32, u32, bool)>,
    pub(crate) reveal: crate::reveal::Reveal,
    cursor_local: bool,
    cursor_serial: Option<u64>,
    pub(crate) scratch: Vec<u32>,
    bytes: Vec<u8>,
    /// Records, receiving, composing, converting, in milliseconds, and pixels.
    timings: [f64; 5],
}

pub type Shared = Rc<RefCell<Connection>>;

mod apply;
mod check;
mod cursor;
mod film;
mod health;
mod open;
mod outbox;
mod route;
mod standby;
mod start;
mod timing;
pub use start::{start_from, Device};

/// Handles a message from the page.
pub fn handle(conn: &Shared, message: &JsValue) {
    let Some((tag, args)) = bridge::split(message) else {
        return;
    };
    if tag == bridge::RESUME {
        resume(conn);
        return;
    }
    if tag == bridge::DISPLAY_RATE {
        let hz = args.get(0).as_f64().unwrap_or(0.0);
        conn.borrow_mut().display_rate(hz);
        return;
    }
    if tag == bridge::LOCAL_NETWORK {
        route::local_network(conn, &args.get(0).as_string().unwrap_or_default());
        return;
    }
    if tag == bridge::TAKE_BACK {
        {
            let mut e = conn.borrow_mut();
            e.goodbye = None;
            e.showing_code = false;
            e.held = false;
        }
        connect(conn);
        return;
    }
    let mut e = conn.borrow_mut();
    match tag.as_str() {
        bridge::INPUT => {
            let msgs: Vec<Message> = args
                .iter()
                .filter_map(|a| a.dyn_into::<Uint8Array>().ok())
                .filter_map(|a| vitral_proto::decode(&a.to_vec()).ok())
                .collect();
            e.send(&msgs);
            // What this device's user does shows without the film's delay.
            e.film_input();
        }
        bridge::CURSOR_LOCAL => {
            e.cursor_local = args.get(0).as_bool().unwrap_or(false);
            e.draw();
        }
        // The page's notes go at once: a request noted may end the link.
        bridge::NOTE => {
            e.health.notes.extend(args.get(0).as_string());
            e.send_notes();
        }
        bridge::DRAWN => {
            e.pace.drawn(args.get(0).as_f64().unwrap_or(0.0) as u64);
            if std::mem::take(&mut e.draw_waits) {
                e.draw();
            }
            e.page_caught_up();
        }
        bridge::VIDEO_SHOWN => {
            e.picture_shown_by_page(args.get(0).as_f64().unwrap_or(0.0) as u32);
            e.page_caught_up();
        }
        bridge::SOUND => e.sound_port(&args.get(0)),
        bridge::HANG_UP => e.hang_up(args.get(0).as_string().as_deref().unwrap_or(status::ENDED)),
        bridge::QUERY => {
            let id = args.get(0);
            let answer = e.answer(&args.get(1).as_string().unwrap_or_default(), &args.get(2));
            e.post(bridge::ANSWER, &[id, answer], None);
        }
        _ => {}
    }
}

pub(crate) use route::resume;

use open::connect;

impl Connection {
    /// Sends the page a message. What changes the picture waits for the
    /// end of this turn, and goes with the rest of it in one message
    /// ([`outbox`]); anything else goes now, or in its place among what
    /// waits.
    pub(crate) fn post(&self, tag: &str, args: &[JsValue], transfer: Option<&JsValue>) {
        let message = bridge::message(tag, args);
        // Behind what is queued, a message keeps its place.
        if !outbox::drawn(tag) && self.outbox.is_empty() {
            (self.post)(message, transfer);
        } else if self.outbox.push(message, transfer) {
            let this = self.this.clone();
            bridge::soon(move || {
                if let Some(conn) = this.upgrade() {
                    outbox::flush(&conn);
                }
            });
        }
    }

    /// Shows why the session failed, and closes the link.
    fn fail(&mut self, error: String) {
        self.drop_standby();
        self.health.closed(&error);
        self.post(bridge::SHOW, &[status::FAILED.into(), error.into()], None);
        self.stage = Stage::Closed;
        if let Some(socket) = &self.socket {
            socket.close();
        }
    }

    fn send_records(&self, records: Vec<Vec<u8>>) -> Result<(), String> {
        let socket = self.socket.as_ref().ok_or("the connection closed")?;
        for record in records {
            if !socket.send(&record) {
                return Err("the connection closed".to_owned());
            }
        }
        Ok(())
    }

    pub(crate) fn send(&mut self, msgs: &[Message]) {
        let Stage::Ready(session) = &mut self.stage else {
            return;
        };
        let mut records = Vec::new();
        for msg in msgs {
            match session.sealer.seal(msg) {
                Ok(r) => records.extend(r),
                Err(_) => return,
            }
        }
        let _ = self.send_records(records);
    }

    fn on_record(&mut self, record: &[u8]) -> Result<(), String> {
        match std::mem::replace(&mut self.stage, Stage::Closed) {
            Stage::Preamble => {
                if record != PREAMBLE {
                    return Err("the computer does not speak the secure Vitral link".into());
                }
                // A new session: the last picture stays on the canvas until
                // the new one arrives.
                self.new_receiver();
                self.videos.clear();
                for (_, (picture, _)) in std::mem::take(&mut self.held_pictures) {
                    crate::video::close(&picture);
                }
                // Videos drawn straight stay until the new session's picture
                // is drawn below them: `draw` then drops them.
                self.backlog.clear();
                self.film_reset();
                self.in_frame = false;
                self.pace.reset_inflight();
                self.draw_waits = false;
                self.audio.lane = Default::default();
                self.cursor_opener.clear();
                self.waiting = None;
                self.page_wait.end();
                self.output = None;
                self.reveal.reset();
                self.cursor_serial = None;
                let handshake =
                    Handshake::new(Side::Receiver, &self.identity, &self.device.name, None)
                        .map_err(|e| e.to_string())?;
                self.stage = Stage::Handshaking(Box::new(handshake));
            }
            Stage::Handshaking(mut handshake) => {
                let status = handshake
                    .receive(record, &self.trust)
                    .map_err(|e| self.pairing_refused(&handshake, &e))?;
                self.send_records(handshake.take_output())?;
                match status {
                    Status::ShowCode(code) => {
                        self.step("pairing code shown");
                        self.showing_code = true;
                        self.post(bridge::SHOW, &[status::CODE.into(), code.into()], None);
                        self.stage = Stage::Handshaking(handshake);
                    }
                    Status::Established => {
                        self.step("secure");
                        self.showing_code = false;
                        let (session, peer, key) = handshake.finish().map_err(|e| e.to_string())?;
                        self.post(bridge::PEER, &[peer.name.as_str().into()], None);
                        if peer.paired_now {
                            let _ = self.trust.add(key, Side::Sender, &peer.name);
                            self.post(bridge::TRUSTED, &[self.trust.to_text().into()], None);
                        }
                        if self.startup.first.is_none() {
                            self.post(bridge::SHOW, &[status::PREPARING.into(), "".into()], None);
                        }
                        self.stage = Stage::Ready(Box::new(session));
                        self.greet();
                    }
                    Status::Waiting | Status::NeedsCode => {
                        self.stage = Stage::Handshaking(handshake);
                    }
                }
            }
            Stage::Ready(mut session) => {
                let started = bridge::now();
                self.health.arrived(started);
                session.opener.push(record).map_err(|e| e.to_string())?;
                let mut needs_draw = false;
                while let Some(msg) = session.opener.next_message().map_err(|e| e.to_string())? {
                    needs_draw |= self.arrived(msg)?;
                }
                self.stage = Stage::Ready(session);
                self.film_acknowledge();
                if needs_draw {
                    self.apply_backlog()?;
                    self.timings[0] += 1.0;
                    self.timings[1] += bridge::now() - started;
                    self.draw();
                }
            }
            Stage::Closed => {}
        }
        Ok(())
    }

    /// Bytes of the audio lane; an untrusted lane closes the link.
    fn on_lane(&mut self, bytes: &[u8]) -> Result<(), String> {
        if !matches!(self.stage, Stage::Ready(_)) {
            return Ok(());
        }
        for msg in self.audio.lane.take(bytes)? {
            let _ = self.arrived(msg)?;
        }
        Ok(())
    }

    /// Applies received messages until one waits for a decoded picture, a
    /// decoded picture for the page ([`Self::held_picture_waits`]), or the
    /// frame of a film for its time ([`Self::film_waits`]).
    fn apply_backlog(&mut self) -> Result<(), String> {
        let applied = self.apply_due();
        self.film_applied();
        applied
    }

    fn apply_due(&mut self) -> Result<(), String> {
        while self.waiting.is_none() {
            if self.backlog.is_empty() || self.held_picture_waits() || self.film_waits() {
                break;
            }
            let Some(msg) = self.backlog.pop_front() else {
                break;
            };
            self.on_message(msg)?;
        }
        Ok(())
    }

    /// Resumes applying received messages once a picture arrived.
    pub(crate) fn resume(&mut self) {
        let drains = matches!(self.stage, Stage::Closed) && self.film_drains();
        if !matches!(self.stage, Stage::Ready(_)) && !drains {
            return;
        }
        match self.apply_backlog() {
            Ok(()) => self.draw(),
            Err(error) => self.fail(error),
        }
    }
}

thread_local! {
    static WORKER: RefCell<Option<Shared>> = const { RefCell::new(None) };
}

/// Runs the link side in the Web Worker started via [`bridge::START`].
#[wasm_bindgen]
pub fn worker_main() -> Result<(), JsValue> {
    let scope: web_sys::DedicatedWorkerGlobalScope = js_sys::global().dyn_into()?;
    let post: Post = {
        let scope = scope.clone();
        Rc::new(move |message: JsValue, transfer: Option<&JsValue>| {
            // What is handed over: one object, or a list of them.
            let _ = match transfer {
                Some(t) if Array::is_array(t) => scope.post_message_with_transfer(&message, t),
                Some(t) => scope.post_message_with_transfer(&message, &Array::of1(t)),
                None => scope.post_message(&message),
            };
        })
    };
    let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
        let message = event.data();
        let running = WORKER.with(|w| w.borrow().clone());
        match running {
            Some(conn) => handle(&conn, &message),
            None => {
                let Some((tag, args)) = bridge::split(&message) else {
                    return;
                };
                if tag == bridge::START {
                    let conn = start_from(Rc::clone(&post), &args);
                    WORKER.with(|w| *w.borrow_mut() = conn);
                }
            }
        }
    });
    scope.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    on_message.forget();
    scope.post_message(&bridge::message(bridge::READY, &[]))?;
    Ok(())
}
