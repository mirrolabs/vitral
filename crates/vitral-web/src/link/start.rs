// SPDX-License-Identifier: AGPL-3.0-only
//! Starting the link side: where the page reaches its sender, what it says
//! about its device, and the connection's first state.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::{Rc, Weak};

use js_sys::Array;
use vitral_proto::caps;
use vitral_receiver_core::{Limits, Receiver};
use vitral_transport::identity::{Identity, TrustStore};
use wasm_bindgen::JsCast;

use super::{connect, route, Connection, Shared, Stage};
use crate::bridge::{self, Post};
use crate::routes::Routes;
use crate::socket::{self, Target};
use crate::startup::Startup;
use crate::{audio, video};

/// What a sender may make this page hold: less than the default, since a
/// page has far less memory than a program of its own.
pub(super) fn limits() -> Limits {
    Limits {
        max_cache_bytes: 256 << 20,
        ..Limits::default()
    }
}

/// How a page reaches its sender: the WebSocket address of the sender that
/// served it, if it was, and the routes to the sender named in its address,
/// if one is.
pub struct Reach {
    pub websocket: Option<String>,
    pub webtransport: Option<Routes>,
}

/// Where a page links first, the WebSocket to fall back to, and the routes
/// it tries over WebTransport.
type Targets = (Target, Option<Target>, Option<Routes>);

impl Reach {
    /// WebTransport where the page names a sender and the browser has it,
    /// through its first route, else the WebSocket.
    fn targets(self) -> Option<Targets> {
        let websocket = self.websocket.map(Target::WebSocket);
        let routes = self
            .webtransport
            .filter(|routes| socket::can_open(&route::target(routes)));
        match (routes, websocket) {
            (Some(routes), fallback) => Some((route::target(&routes), fallback, Some(routes))),
            (None, Some(ws)) => Some((ws, None, None)),
            (None, None) => None,
        }
    }
}

/// Starts the link side with the arguments of a [`bridge::START`] message.
pub fn start_from(post: Post, args: &Array) -> Option<Shared> {
    let text = |i: u32| args.get(i).as_string().unwrap_or_default();
    let websocket = Some(text(0)).filter(|url| !url.is_empty());
    let reach = Reach {
        websocket,
        webtransport: Routes::from_fragment(&text(4)),
    };
    let rgba = args.get(3).as_bool().unwrap_or(true);
    let number = |i: u32| args.get(i).as_f64().unwrap_or(0.0) as u32;
    let device = Device {
        name: Some(text(5))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "Web browser".into()),
        screen: Some((number(6), number(7))).filter(|&(w, h)| w > 0 && h > 0),
        rate: None,
    };
    let conn = start(post, reach, device, &text(1), &text(2), rgba)?;
    let mut c = conn.borrow_mut();
    // Why the page draws with a 2D canvas, said with what it draws with.
    c.why_2d = text(8);
    // When the page started, which its steps count from.
    let began = args.get(9).as_f64().filter(|&t| t > 0.0);
    let began = began.unwrap_or_else(bridge::epoch);
    c.startup = Startup::new(began);
    // What the page did before.
    if let Ok(marks) = args.get(10).dyn_into::<Array>() {
        for mark in marks.iter() {
            let mark = Array::from(&mark);
            if let (Some(what), Some(at)) = (mark.get(0).as_string(), mark.get(1).as_f64()) {
                c.startup.step(what, began + at);
            }
        }
    }
    c.step("link side started");
    drop(c);
    // The link opens at once, while the page asks the browser what it
    // decodes and plays, which only its greeting needs: asking first held
    // the link back.
    connect(&conn);
    let video = Rc::clone(&conn);
    video::probe(move |video_caps| {
        let mut c = video.borrow_mut();
        c.video_caps = video_caps;
        c.step("decoders known");
        c.probed(1);
    });
    let sound = Rc::clone(&conn);
    audio::probe(move |audio_caps| {
        let mut c = sound.borrow_mut();
        c.audio.caps = audio_caps;
        c.step("sound known");
        c.probed(2);
    });
    Some(conn)
}

impl Connection {
    /// A receiver core for a new session, which takes what the page offers:
    /// the video codecs and the sound the browser plays, as far as known.
    pub(super) fn new_receiver(&mut self) {
        // The sound on a lane of its own where the link has one.
        let lane = match self.target {
            Target::WebTransport(..) if self.audio.caps != 0 => caps::AUDIO_LANE,
            _ => 0,
        };
        let cursor_dg = match self.target {
            Target::WebTransport(..) => caps::CURSOR_DATAGRAMS,
            _ => 0,
        };
        let scale = if self.video_caps != 0 {
            caps::VIDEO_SCALE
        } else {
            0
        };
        let media = self.video_caps | scale | self.audio.caps | lane | cursor_dg;
        let unless = caps::VIDEO
            | caps::VIDEO_SCALE
            | caps::AUDIO_OPUS
            | caps::AUDIO_LANE
            | caps::CURSOR_DATAGRAMS;
        let caps = (caps::ALL & !unless | media) & !crate::options::without();
        // The second word: the computer's windows and screens, which the
        // menu shows, and a pen; none with `?without=more`.
        let more = match caps & caps::MORE {
            0 => 0,
            _ => caps::more::ALL & !crate::options::without_more(),
        };
        self.receiver = Receiver::with_caps(limits(), caps).with_more_caps(more);
        self.receiver.set_cursor_local(true);
    }

    /// The secure session is open: the page greets the sender with what it
    /// takes, once it knows what the browser decodes and plays.
    pub(super) fn greet(&mut self) {
        if self.probed != 3 {
            self.greet_waits = true;
            return;
        }
        self.greet_waits = false;
        self.new_receiver();
        let hello = self.receiver.hello();
        self.send(&[hello]);
    }

    /// The browser said what it decodes (1) or plays (2): a greeting that
    /// waited for it goes.
    fn probed(&mut self, what: u8) {
        self.probed |= what;
        if self.greet_waits && matches!(self.stage, Stage::Ready(_)) {
            self.greet();
        }
    }
}

/// What the page tells the sender about its device.
pub struct Device {
    /// Such as "iPad · Safari".
    pub name: String,
    /// The screen's size in pixels, for a sender that makes a screen for it.
    pub screen: Option<(u32, u32)>,
    /// How many pictures a second it shows, once the page measured it.
    pub rate: Option<u16>,
}

/// Starts the link side for a page that reaches its sender as `reach` says;
/// `identity` and `trust` are the device's, as text.
pub fn start(
    post: Post,
    reach: Reach,
    device: Device,
    identity: &str,
    trust: &str,
    rgba: bool,
) -> Option<Shared> {
    let identity = Identity::from_text(identity)?;
    let (target, fallback, routes) = reach.targets()?;
    let conn = Rc::new(RefCell::new(Connection {
        this: Weak::new(),
        post,
        target,
        fallback,
        routes,
        probe: Default::default(),
        failed_links: 0,
        link_began: 0.0,
        ever_connected: false,
        generation: 0,
        minted: 0,
        standby: None,
        held: false,
        goodbye: None,
        showing_code: false,
        code_failed: false,
        rgba,
        why_2d: String::new(),
        identity,
        device,
        trust: TrustStore::from_text(trust),
        socket: None,
        stage: Stage::Closed,
        receiver: {
            let mut r = Receiver::new(limits());
            // The page draws the cursor itself, on the GPU or on a layer
            // of its own: the picture leaves it out.
            r.set_cursor_local(true);
            r
        },
        video_caps: 0,
        probed: 0,
        greet_waits: false,
        videos: HashMap::new(),
        pace: Default::default(),
        held_pictures: Default::default(),
        in_frame: false,
        outbox: Default::default(),
        draw_waits: false,
        audio: Default::default(),
        direct: Default::default(),
        masks: std::collections::BTreeMap::new(),
        cursor_at: None,
        cursor_opener: Default::default(),
        backlog: VecDeque::new(),
        film: super::film::Playing::new(crate::options::film_off()),
        waiting: None,
        page_wait: Default::default(),
        decoded: 0,
        output: None,
        health: Default::default(),
        startup: Default::default(),
        pending_output: None,
        reveal: Default::default(),
        cursor_local: false,
        cursor_serial: None,
        scratch: Vec::new(),
        bytes: Vec::new(),
        timings: [0.0; 5],
    }));
    video::set_this(&conn);
    super::health::watch(Rc::downgrade(&conn));
    Some(conn)
}
