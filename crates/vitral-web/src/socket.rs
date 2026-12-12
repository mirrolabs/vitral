// SPDX-License-Identifier: AGPL-3.0-only
//! The browser's end of a link, carrying records of the secure link: a
//! WebSocket to the sender that served the page (specification, section
//! 3.2), or a WebTransport session to the sender named in the page's address
//! (docs/browser-link.md, through `www/transport.js`). The link side uses
//! either the same way; a WebTransport link may also carry the audio lane
//! (`vitral_transport::lane`).

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Array, Uint8Array};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{BinaryType, MessageEvent, WebSocket};

#[wasm_bindgen(raw_module = "./transport.js")]
extern "C" {
    type StreamLink;

    #[wasm_bindgen(constructor)]
    fn new(
        url: &str,
        hashes: &Array,
        quick: bool,
        held: bool,
        on_open: &js_sys::Function,
        on_record: &js_sys::Function,
        on_lane: &js_sys::Function,
        on_datagram: &js_sys::Function,
        on_close: &js_sys::Function,
    ) -> StreamLink;

    #[wasm_bindgen(method)]
    fn send(this: &StreamLink, record: &[u8]) -> bool;

    #[wasm_bindgen(method)]
    fn close(this: &StreamLink);

    /// Lets a held link open its stream, now or once its session opens.
    #[wasm_bindgen(method)]
    fn proceed(this: &StreamLink);
    /// Why the link failed, as the browser said: the error's name and
    /// message, or "" if it did not.
    #[wasm_bindgen(method)]
    fn why(this: &StreamLink) -> String;

    /// The sessions of the link that did not open.
    #[wasm_bindgen(method, js_name = failedSessions)]
    fn failed_sessions(this: &StreamLink) -> u32;

    /// The chunks read from the link, when the last was read, unframed bytes
    /// pending, and writes still in flight.
    #[wasm_bindgen(method)]
    fn reads(this: &StreamLink) -> Vec<f64>;

    #[wasm_bindgen(js_name = hasWebTransport)]
    fn has_web_transport() -> bool;

    #[wasm_bindgen(js_name = probe)]
    fn probe_js(url: &str, hashes: &Array, ms: u32, answer: &JsValue);

    #[wasm_bindgen(js_name = resetAttempts)]
    fn reset_attempts_js();
}

/// Gives the next WebTransport link its second attempt again, as after one
/// that opened (`www/transport.js`): after the device wakes or its network
/// comes back.
pub fn reset_attempts() {
    reset_attempts_js();
}

/// Tries whether a WebTransport session to `url` opens within `ms`
/// milliseconds, without opening a link: `answer` is told once.
pub fn probe(url: &str, hashes: &[Vec<u8>], ms: u32, answer: impl FnOnce(bool) + 'static) {
    let answer = Closure::once_into_js(move |answered: bool| answer(answered));
    probe_js(url, &fingerprints(hashes), ms, &answer);
}

/// The certificates' fingerprints, as WebTransport takes them.
fn fingerprints(hashes: &[Vec<u8>]) -> Array {
    hashes
        .iter()
        .map(|h| JsValue::from(Uint8Array::from(h.as_slice())))
        .collect()
}

/// Where the link goes.
#[derive(Clone)]
pub enum Target {
    /// A WebSocket address, of the sender that served the page.
    WebSocket(String),
    /// A WebTransport address, and the fingerprints of the certificates the
    /// sender may present.
    WebTransport(String, Vec<Vec<u8>>),
}

/// How a WebTransport link opens (`www/transport.js`).
#[derive(Clone, Copy, Default)]
pub struct Opening {
    /// A USB link with other ways after it: given up sooner if it does not
    /// open.
    pub quick: bool,
    /// Held once its session opens, before its stream: `on_open` is called
    /// then, and again once the stream is open after [`Socket::proceed`].
    pub held: bool,
}

/// Counters from a WebTransport link (`www/transport.js`).
#[derive(Clone, Copy, Debug)]
pub struct ReadStats {
    pub chunks: f64,
    pub last_read: f64,
    pub pending_bytes: f64,
    pub writes_pending: f64,
    pub writes_queued: f64,
    pub write_batches: f64,
}

/// An open link: the first record sent is the preamble.
pub struct Socket(Kind);

enum Kind {
    /// A WebSocket, and how it closed, as its close event said.
    Web(WebSocket, Rc<RefCell<String>>),
    Transport(StreamLink),
}

impl Socket {
    /// Sends one record; false if the link is closed.
    pub fn send(&self, record: &[u8]) -> bool {
        match &self.0 {
            Kind::Web(ws, _) => ws.send_with_u8_array(record).is_ok(),
            Kind::Transport(link) => link.send(record),
        }
    }

    /// Counters from a WebTransport link; a WebSocket does not count them.
    pub fn reads(&self) -> Option<ReadStats> {
        match &self.0 {
            Kind::Web(..) => None,
            Kind::Transport(link) => match link.reads()[..] {
                [chunks, last_read, pending_bytes, writes_pending, writes_queued, write_batches] => {
                    Some(ReadStats {
                        chunks,
                        last_read,
                        pending_bytes,
                        writes_pending,
                        writes_queued,
                        write_batches,
                    })
                }
                [chunks, last_read, pending_bytes, writes_pending] => Some(ReadStats {
                    chunks,
                    last_read,
                    pending_bytes,
                    writes_pending,
                    writes_queued: 0.0,
                    write_batches: 0.0,
                }),
                [chunks, last_read] => Some(ReadStats {
                    chunks,
                    last_read,
                    pending_bytes: 0.0,
                    writes_pending: 0.0,
                    writes_queued: 0.0,
                    write_batches: 0.0,
                }),
                _ => None,
            },
        }
    }

    pub fn close(&self) {
        match &self.0 {
            Kind::Web(ws, _) => {
                let _ = ws.close();
            }
            Kind::Transport(link) => link.close(),
        }
    }

    /// Lets a link opened held ([`Opening::held`]) open its stream: at once
    /// if its session is open, else as soon as it opens. A WebSocket is
    /// never held.
    pub fn proceed(&self) {
        if let Kind::Transport(link) = &self.0 {
            link.proceed();
        }
    }
    /// The WebTransport sessions of the link that did not open, which Chrome
    /// counts against the page ([`crate::throttle`]); none for a WebSocket.
    pub fn failed_sessions(&self) -> u32 {
        match &self.0 {
            Kind::Web(..) => 0,
            Kind::Transport(link) => link.failed_sessions(),
        }
    }

    /// Why the link failed or closed, as the browser said, for the page's
    /// steps; `None` if it said nothing.
    pub fn why(&self) -> Option<String> {
        let said = match &self.0 {
            Kind::Web(_, closed) => closed.borrow().clone(),
            Kind::Transport(link) => link.why(),
        };
        Some(said).filter(|s| !s.is_empty())
    }
}

/// What a WebSocket's close event says: its code, whether it closed
/// cleanly, and its reason.
fn close_event(event: &JsValue) -> String {
    let get = |key: &str| js_sys::Reflect::get(event, &key.into()).ok();
    let code = get("code").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let clean = get("wasClean").and_then(|v| v.as_bool()).unwrap_or(false);
    let reason = get("reason")
        .and_then(|v| v.as_string())
        .unwrap_or_default();
    let how = if clean { "clean" } else { "not clean" };
    if reason.is_empty() {
        format!("CloseEvent: code {code}, {how}")
    } else {
        format!("CloseEvent: code {code}, {how}: {reason}")
    }
}

/// True if the browser can open `target`.
pub fn can_open(target: &Target) -> bool {
    match target {
        Target::WebSocket(_) => true,
        Target::WebTransport(..) => has_web_transport(),
    }
}

/// Opens a link to `target`. The callbacks live as long as the page: a page
/// opens a link at a time, or two while one replaces the other, every few
/// seconds at most. `on_lane` gets the bytes of the audio lane, which only a
/// WebTransport link has; so is only a WebTransport link opened as
/// `opening` says.
pub fn open(
    target: &Target,
    opening: Opening,
    on_open: impl FnMut() + 'static,
    on_record: impl FnMut(&[u8]) + 'static,
    on_lane: impl FnMut(&[u8]) + 'static,
    on_datagram: impl FnMut(&[u8]) + 'static,
    on_close: impl FnMut() + 'static,
) -> Option<Socket> {
    let on_open = Closure::<dyn FnMut()>::new(on_open);
    let kind = match target {
        Target::WebSocket(url) => open_websocket(url, &on_open, on_record, on_close)?,
        Target::WebTransport(url, hashes) => {
            let callbacks = (on_record, on_lane, on_datagram, on_close);
            open_webtransport(url, hashes, opening, &on_open, callbacks)
        }
    };
    on_open.forget();
    Some(Socket(kind))
}

/// Opens a WebSocket to `url`, which carries records only.
fn open_websocket(
    url: &str,
    on_open: &Closure<dyn FnMut()>,
    mut on_record: impl FnMut(&[u8]) + 'static,
    mut on_close: impl FnMut() + 'static,
) -> Option<Kind> {
    let ws = WebSocket::new(url).ok()?;
    let closed = Rc::new(RefCell::new(String::new()));
    let said = Rc::clone(&closed);
    let on_close = Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| {
        *said.borrow_mut() = close_event(&event);
        on_close();
    });
    ws.set_binary_type(BinaryType::Arraybuffer);
    let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
        if let Ok(buffer) = e.data().dyn_into::<js_sys::ArrayBuffer>() {
            on_record(&Uint8Array::new(&buffer).to_vec());
        }
    });
    ws.set_onopen(Some(on_open.as_ref().unchecked_ref()));
    ws.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    ws.set_onclose(Some(on_close.as_ref().unchecked_ref()));
    on_message.forget();
    on_close.forget();
    Some(Kind::Web(ws, closed))
}

/// Opens a WebTransport link to `url` (`www/transport.js`), whose callbacks
/// get, in order: records, the audio lane's bytes, datagrams, and the
/// close.
fn open_webtransport(
    url: &str,
    hashes: &[Vec<u8>],
    opening: Opening,
    on_open: &Closure<dyn FnMut()>,
    (mut on_record, mut on_lane, mut on_datagram, on_close): (
        impl FnMut(&[u8]) + 'static,
        impl FnMut(&[u8]) + 'static,
        impl FnMut(&[u8]) + 'static,
        impl FnMut() + 'static,
    ),
) -> Kind {
    let on_close = Closure::<dyn FnMut()>::new(on_close);
    let hashes = fingerprints(hashes);
    let on_record = Closure::<dyn FnMut(Uint8Array)>::new(move |r: Uint8Array| {
        on_record(&r.to_vec());
    });
    let on_lane = Closure::<dyn FnMut(Uint8Array)>::new(move |b: Uint8Array| {
        on_lane(&b.to_vec());
    });
    let on_datagram = Closure::<dyn FnMut(Uint8Array)>::new(move |b: Uint8Array| {
        on_datagram(&b.to_vec());
    });
    let link = StreamLink::new(
        url,
        &hashes,
        opening.quick,
        opening.held,
        on_open.as_ref().unchecked_ref(),
        on_record.as_ref().unchecked_ref(),
        on_lane.as_ref().unchecked_ref(),
        on_datagram.as_ref().unchecked_ref(),
        on_close.as_ref().unchecked_ref(),
    );
    on_record.forget();
    on_lane.forget();
    on_datagram.forget();
    on_close.forget();
    Kind::Transport(link)
}
