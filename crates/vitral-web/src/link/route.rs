// SPDX-License-Identifier: AGPL-3.0-only
//! Where the link goes: through the routes the page's address names, USB
//! links first ([`crate::routes`], docs/usb.md), the next tried when one
//! brings nothing, and the WebSocket after repeated links that brought
//! nothing; and, while the screen shows through the network, a USB link
//! tried now and then, taken once it answers.

use std::io;
use std::rc::Rc;

use vitral_transport::handshake::Handshake;

use super::{Connection, Shared, Stage};
use crate::routes::Routes;
use crate::socket::{self, Target};
use crate::{bridge, status};

/// After this many rounds of links in a row that close before the
/// sender's first record, each route tried in each, WebTransport gives way to
/// the WebSocket, where there is one; more once WebTransport has worked, as
/// a phone waking or a network changing fails a few links before it works
/// again.
const LINKS_BEFORE_FALLBACK: u32 = 3;
const LINKS_BEFORE_FALLBACK_ONCE_CONNECTED: u32 = 8;

/// How often, in milliseconds, a page that shows the screen through the
/// network tries the computer's USB link: a cable plugged in is taken
/// within this long.
const PROBE_MS: f64 = 5000.0;
/// How long a USB link may take to answer, in milliseconds: a cable
/// answers in a few.
const PROBE_WAIT_MS: u32 = 1500;

/// The tries of a USB link: whether one is under way, and when the last
/// started; also tracks whether local-network permission was previously blocked.
#[derive(Default)]
pub(super) struct Probe {
    running: bool,
    last: f64,
    lna_blocked: bool,
}

impl Probe {
    pub(super) fn reset(&mut self) {
        self.running = false;
    }
}

/// The link to the route `routes` tries now.
pub(super) fn target(routes: &Routes) -> Target {
    Target::WebTransport(routes.current().url.clone(), routes.hashes.clone())
}

impl Connection {
    /// The sender's first record arrived through this link.
    pub(super) fn answered(&mut self) {
        self.failed_links = 0;
        self.ever_connected = true;
        if let Some(routes) = &mut self.routes {
            routes.answered();
        }
    }

    /// Resets per-link clocks, in-flight pacing credits, reconnect backoff
    /// and the second attempt of a WebTransport link before opening a fresh
    /// link on wake or network recovery.
    pub(super) fn prepare_resume(&mut self) {
        self.health.restart();
        self.pace.reset_inflight();
        self.draw_waits = false;
        self.waiting = None;
        self.page_wait.end();
        self.failed_links = 0;
        self.probe.reset();
        self.audio_stop();
        socket::reset_attempts();
    }

    /// Closes the link, if one is open or opening, and the link beside it,
    /// if any.
    pub(super) fn drop_socket(&mut self) {
        self.drop_standby();
        let socket = self.socket.take();
        self.close_socket(socket);
    }

    /// Closes `socket`, if any, and tells the page how many of its sessions
    /// did not open ([`crate::throttle`]).
    pub(super) fn close_socket(&self, socket: Option<socket::Socket>) {
        let Some(socket) = socket else {
            return;
        };
        socket.close();
        let failed = socket.failed_sessions();
        if failed > 0 {
            self.post(bridge::FAILED_SESSIONS, &[failed.into()], None);
        }
    }

    /// True if the link tried now is a USB link with other routes after it:
    /// given up sooner, a cable that does not answer at once being
    /// unplugged.
    pub(super) fn quick(&self) -> bool {
        let others = self.routes.as_ref().is_some_and(|r| r.count() > 1);
        self.via() == "usb" && others
    }

    /// How the link goes, for the page: "usb" over a USB link, "network"
    /// over another WebTransport route, and "" over the WebSocket, which the
    /// page itself knows of.
    pub(super) fn via(&self) -> &'static str {
        match (&self.target, &self.routes) {
            (Target::WebTransport(..), Some(routes)) if routes.current().usb => "usb",
            (Target::WebTransport(..), _) => "network",
            (Target::WebSocket(_), _) => "",
        }
    }

    /// Closes the link and stops automatic retries until the page asks again
    /// ([`bridge::TAKE_BACK`]). Used both when the user disconnects from the
    /// corner menu ([`status::ENDED`]) and when the page detects the computer is
    /// offline or unreachable ([`status::LOST`]).
    pub(super) fn hang_up(&mut self, why: &str) {
        // The closing link's callbacks, and a retry already planned, are
        // of a link the page dropped.
        self.generation = self.mint();
        self.held = true;
        self.goodbye = None;
        self.showing_code = false;
        let reason = if why == status::LOST {
            "the computer is unreachable"
        } else {
            "the user disconnected"
        };
        if matches!(self.stage, Stage::Ready(_)) {
            self.health.closed(reason);
        }
        let error = self.socket.as_ref().and_then(socket::Socket::why);
        self.drop_socket();
        self.stage = Stage::Closed;
        let said = crate::startup::closed_because(reason, bridge::online(), error.as_deref());
        self.step(&format!("link closed ({said})"));
        self.audio_stop();
        self.post(bridge::SHOW, &[why.into(), "".into()], None);
        let closed = [false.into(), false.into(), false.into()];
        self.post(bridge::CONNECTED, &closed, None);
    }

    /// The handshake of this link failed with `error`, given as text; the
    /// page waits for its user after it where [`crate::pairing::refused`]
    /// says so.
    pub(super) fn pairing_refused(&mut self, handshake: &Handshake, error: &io::Error) -> String {
        self.code_failed = crate::pairing::refused(&mut self.trust, handshake, error);
        error.to_string()
    }

    /// The link closed: says so; a link that brought nothing gives way to
    /// the next route, at once while some are untried; after repeated rounds
    /// of them, to the WebSocket. Returns whether to connect again by
    /// itself: not when another device took the screen, or the two would
    /// take it from each other; nor when pairing was not completed, which
    /// the user starts again, or two pages would keep replacing each
    /// other's code.
    pub(super) fn closed(&mut self) -> bool {
        if matches!(self.stage, Stage::Ready(_)) {
            self.film_closed();
        }
        // Another route is still to try: not yet a failure to reach it.
        let mut untried = false;
        if matches!(self.stage, Stage::Preamble) {
            let over_webtransport = matches!(self.target, Target::WebTransport(..));
            if let (Some(routes), true) = (&mut self.routes, over_webtransport) {
                untried = !routes.failed();
                self.target = target(routes);
            }
            if !untried {
                self.failed_links += 1;
            }
        }
        let failed = std::mem::take(&mut self.code_failed);
        let unpaired = (std::mem::take(&mut self.showing_code)
            && matches!(self.stage, Stage::Handshaking(_)))
            || failed;
        let why = match self.goodbye.take() {
            Some(vitral_proto::goodbye::REPLACED) => status::REPLACED,
            Some(_) => status::STOPPED,
            None if unpaired => status::UNPAIRED,
            // Closed before this link showed the screen: it was never
            // connected, so it is not said to be disconnected.
            None if !matches!(self.stage, Stage::Ready(_) | Stage::Closed) => status::UNREACHED,
            None => status::DISCONNECTED,
        };
        if matches!(self.stage, Stage::Ready(_)) {
            self.health.closed(why);
        }
        let error = self.socket.as_ref().and_then(socket::Socket::why);
        let said = crate::startup::closed_because(why, bridge::online(), error.as_deref());
        self.step(&format!("link closed ({said})"));
        let said = !matches!(self.stage, Stage::Closed) || why != status::DISCONNECTED;
        if said && !(untried && why == status::UNREACHED) {
            self.post(bridge::SHOW, &[why.into(), "".into()], None);
        }
        self.stage = Stage::Closed;
        self.drop_socket();
        self.audio_stop();
        self.post(
            bridge::CONNECTED,
            &[false.into(), false.into(), false.into()],
            None,
        );
        let before_fallback = if self.ever_connected {
            LINKS_BEFORE_FALLBACK_ONCE_CONNECTED
        } else {
            LINKS_BEFORE_FALLBACK
        };
        if self.failed_links >= before_fallback {
            if let Some(fallback) = self.fallback.take() {
                self.target = fallback;
            }
        }
        self.held = matches!(why, status::REPLACED | status::UNPAIRED | status::STOPPED);
        !self.held
    }
}

/// Reopens the link after the page returns from hidden, unless it was
/// closed on purpose or is alive.
///
/// A link that went on bringing data while the page was hidden is kept: the
/// screen it shows is current, and the computer's sound, which played on
/// meanwhile, is not cut by a new link. A phone that slept comes back with
/// a link that brought nothing for a while, which may have died without a
/// word: that link is opened again at once.
pub(crate) fn resume(conn: &Shared) {
    {
        let mut e = conn.borrow_mut();
        if e.held || e.showing_code {
            return;
        }
        if matches!(e.stage, Stage::Ready(_)) && e.health.alive(bridge::now()) {
            return;
        }
        e.drop_socket();
        e.stage = Stage::Closed;
        e.prepare_resume();
    }
    super::connect(conn);
}

/// The browser's answer to whether the page may reach the local network
/// (`www/main.js`), as the page starts and each time it changes: a step of
/// showing the screen, so that a first link held by the browser's question
/// can be told from one lost on the way. Once allowed, a link waiting to
/// be tried again is tried at once; if permission transitioned from `prompt`
/// or `denied` to `granted`, any pre-permission socket still hanging is torn
/// down and reopened immediately with fresh backoff.
pub(super) fn local_network(conn: &Shared, state: &str) {
    let state: String = state
        .chars()
        .filter(|c| c.is_ascii_alphabetic() || *c == '-')
        .take(16)
        .collect();
    let action = {
        let mut e = conn.borrow_mut();
        e.step(&format!("local network {state}"));
        let was_blocked = e.probe.lna_blocked;
        if state == "prompt" || state == "denied" {
            e.probe.lna_blocked = true;
            0u8
        } else if state == "granted" {
            e.probe.lna_blocked = false;
            let connected = matches!(e.stage, Stage::Ready(_));
            if connected || e.startup.links == 0 || e.held || e.showing_code {
                0
            } else if e.socket.is_none() {
                1
            } else if was_blocked {
                2
            } else {
                0
            }
        } else {
            0
        }
    };
    match action {
        1 => super::connect(conn),
        2 => super::resume(conn),
        _ => {}
    }
}

/// Run by the page's own timer: while the screen shows through the
/// network over WebTransport, tries the computer's USB link every
/// [`PROBE_MS`], and, once it answers, links again through it. The sender
/// serves the new link in place of the old.
pub(super) fn try_usb(conn: &Shared) {
    let (url, hashes, index, generation) = {
        let mut e = conn.borrow_mut();
        let now = bridge::now();
        let due = !e.probe.running && now - e.probe.last >= PROBE_MS;
        let linked = matches!(e.stage, Stage::Ready(_))
            && matches!(e.target, Target::WebTransport(..))
            && !e.held
            && e.standby.is_none();
        if !due || !linked {
            return;
        }
        let Some((index, route)) = e.routes.as_ref().and_then(Routes::better) else {
            return;
        };
        let (url, hashes) = (
            route.url.clone(),
            e.routes.as_ref().map(|r| r.hashes.clone()),
        );
        e.probe.running = true;
        e.probe.last = now;
        (url, hashes.unwrap_or_default(), index, e.generation)
    };
    let weak = Rc::downgrade(conn);
    socket::probe(&url, &hashes, PROBE_WAIT_MS, move |answered| {
        let Some(conn) = weak.upgrade() else {
            return;
        };
        {
            let mut e = conn.borrow_mut();
            e.probe.running = false;
            // The link it would replace is gone already, or another came.
            let same = e.generation == generation && matches!(e.stage, Stage::Ready(_));
            if !answered || !same {
                return;
            }
            if let Some(routes) = &mut e.routes {
                routes.take(index);
                e.target = target(routes);
            }
            e.health
                .notes
                .push("vitral: a USB link answered: the page links again through it".into());
        }
        super::resume(&conn);
    });
}
