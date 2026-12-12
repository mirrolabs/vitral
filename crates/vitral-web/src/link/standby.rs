// SPDX-License-Identifier: AGPL-3.0-only
//! The link opened beside the current one when it went silent, and which
//! of the two the page keeps ([`crate::standby`]).

use super::{open, Connection, Shared, Stage};
use crate::bridge;
use crate::socket::{self, Socket};
use crate::standby::{Beside, Choice};

/// A link opened beside the current one, not taken yet.
pub(super) struct Standby {
    socket: Socket,
    generation: u64,
    beside: Beside,
    /// When it began, as [`bridge::epoch`] tells it, for the steps of
    /// showing the screen.
    began_epoch: f64,
}

/// Opens a link beside the current one, which went silent: the link the page
/// would have opened in its place, with the same attempts, held once its
/// session opens.
pub(super) fn open(conn: &Shared) {
    let generation = {
        let mut e = conn.borrow_mut();
        e.drop_standby();
        socket::reset_attempts();
        e.mint()
    };
    let Some(socket) = open::open_socket(conn, generation, true) else {
        super::resume(conn);
        return;
    };
    conn.borrow_mut().standby = Some(Standby {
        socket,
        generation,
        beside: Beside::new(bridge::now()),
        began_epoch: bridge::epoch(),
    });
}

/// The session of the link numbered `generation` opened: if it is the link
/// beside the current one, the current link is kept if it answered, else
/// given [`crate::standby::GRACE_MS`] to answer.
pub(super) fn opened(conn: &Shared, generation: u64) {
    let mut e = conn.borrow_mut();
    let arrived = e.health.last_arrived();
    let Some(standby) = e.standby.as_mut().filter(|s| s.generation == generation) else {
        return;
    };
    if let Some(choice) = standby.beside.opened(arrived, bridge::now()) {
        e.keep(choice);
    }
}

/// The link numbered `generation` closed: if it is the link beside the
/// current one, which failed, the page keeps the current link if it
/// answered again, else links again as after any link that failed.
pub(super) fn failed(conn: &Shared, generation: u64) {
    let choice = {
        let mut e = conn.borrow_mut();
        let arrived = e.health.last_arrived();
        let Some(standby) = e.standby.as_ref().filter(|s| s.generation == generation) else {
            return;
        };
        let choice = standby.beside.failed(arrived, bridge::now());
        e.keep(choice);
        choice
    };
    if choice == Choice::New && conn.borrow_mut().closed() {
        open::reconnect_later(conn);
    }
}

/// Run by the page's timer while a link is open beside the current one:
/// keeps one of the two once [`Beside::waited`] says which.
pub(super) fn tick(conn: &Shared) {
    let mut e = conn.borrow_mut();
    let arrived = e.health.last_arrived();
    let choice = e
        .standby
        .as_ref()
        .and_then(|s| s.beside.waited(arrived, bridge::now()));
    if let Some(choice) = choice {
        e.keep(choice);
    }
}

/// The current link closed: true if a link beside it takes over, as it opens.
/// Not when the sender said why it closed, which the page acts on.
pub(super) fn old_closed(conn: &Shared) -> bool {
    let mut e = conn.borrow_mut();
    if e.standby.is_none() || e.goodbye.is_some() {
        return false;
    }
    e.health.closed("a new link beside it takes over");
    e.take_standby();
    if let Some(socket) = &e.socket {
        socket.proceed();
    }
    true
}

impl Connection {
    /// Keeps the current link, or the link beside it, as `choice` says, and
    /// says which to the sender. The link beside it, if taken, opens its
    /// stream; one whose session failed is closed with it.
    fn keep(&mut self, choice: Choice) {
        let Some(standby) = &self.standby else {
            return;
        };
        let note = standby.beside.note(choice, bridge::now());
        self.health.notes.push(note);
        match choice {
            Choice::Old => {
                self.drop_standby();
                self.send_notes();
            }
            Choice::New => {
                self.take_standby();
                if let Some(socket) = &self.socket {
                    socket.proceed();
                }
            }
        }
    }

    /// Closes the link beside the current one, if any.
    pub(super) fn drop_standby(&mut self) {
        let socket = self.standby.take().map(|s| s.socket);
        self.close_socket(socket);
    }

    /// Makes the link beside the current one current, before its preamble,
    /// and closes the other, as a link opened in its place would.
    fn take_standby(&mut self) {
        let Some(s) = self.standby.take() else {
            return;
        };
        let old = self.socket.replace(s.socket);
        self.close_socket(old);
        self.generation = s.generation;
        self.stage = Stage::Preamble;
        self.link_began = s.beside.began;
        self.link_started(s.began_epoch);
        self.health.restart();
        self.pace.reset_inflight();
        self.draw_waits = false;
        self.waiting = None;
        self.page_wait.end();
        self.probe.reset();
        self.audio_stop();
    }
}
