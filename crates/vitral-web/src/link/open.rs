// SPDX-License-Identifier: AGPL-3.0-only
//! Opening a link: in place of the one open or opening, or beside a silent
//! one ([`super::standby`]); and linking again after one closed.

use std::rc::Rc;

use vitral_transport::secure::PREAMBLE;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use super::{standby, Connection, Shared, Stage};
use crate::bridge;
use crate::socket::{self, Opening, Socket};

/// Opens a link, in place of the one open or opening, if any.
pub(super) fn connect(conn: &Shared) {
    let generation = {
        let mut e = conn.borrow_mut();
        e.drop_socket();
        e.generation = e.mint();
        e.link_began = bridge::now();
        e.link_started(bridge::epoch());
        e.generation
    };
    let Some(socket) = open_socket(conn, generation, false) else {
        reconnect_later(conn);
        return;
    };
    let mut e = conn.borrow_mut();
    e.socket = Some(socket);
    e.stage = Stage::Preamble;
}

/// Opens a link to the current target, whose callbacks act for the link
/// numbered `generation`: the current link's, or a link beside it, `held`
/// once its session opens ([`socket::Opening::held`]). Callbacks of a link
/// that is neither are ignored. `None` if the browser could not start it.
pub(super) fn open_socket(conn: &Shared, generation: u64, held: bool) -> Option<Socket> {
    let current = move |conn: &Shared| conn.borrow().generation == generation;
    let on_open = {
        let conn = Rc::clone(conn);
        move || {
            if !current(&conn) {
                standby::opened(&conn, generation);
                return;
            }
            let mut e = conn.borrow_mut();
            e.step("link open");
            if let Some(socket) = &e.socket {
                socket.send(&PREAMBLE);
            }
        }
    };
    let on_record = {
        let conn = Rc::clone(conn);
        move |record: &[u8]| {
            if !current(&conn) {
                return;
            }
            let mut e = conn.borrow_mut();
            e.answered();
            if let Err(error) = e.on_record(record) {
                e.fail(error);
            }
        }
    };
    let on_lane = {
        let conn = Rc::clone(conn);
        move |bytes: &[u8]| {
            if current(&conn) {
                let mut e = conn.borrow_mut();
                if let Err(error) = e.on_lane(bytes) {
                    e.fail(error);
                }
            }
        }
    };
    let on_datagram = {
        let conn = Rc::clone(conn);
        move |bytes: &[u8]| {
            if current(&conn) {
                conn.borrow_mut().on_datagram(bytes);
            }
        }
    };
    let on_close = {
        let conn = Rc::clone(conn);
        move || {
            if !current(&conn) {
                standby::failed(&conn, generation);
            } else if !standby::old_closed(&conn) && conn.borrow_mut().closed() {
                reconnect_later(&conn);
            }
        }
    };
    let (target, quick) = {
        let e = conn.borrow();
        (e.target.clone(), e.quick())
    };
    socket::open(
        &target,
        Opening { quick, held },
        on_open,
        on_record,
        on_lane,
        on_datagram,
        on_close,
    )
}

/// Links again after the current link closed, after the wait
/// [`crate::routes::wait_before_next`] gives.
pub(super) fn reconnect_later(conn: &Shared) {
    let (wait, generation) = {
        let e = conn.borrow();
        let lasted = bridge::now() - e.link_began;
        let wait = crate::routes::wait_before_next(e.failed_links, e.ever_connected, lasted);
        (wait, e.generation)
    };
    let retry = {
        let conn = Rc::clone(conn);
        // A link opened meanwhile, as on resuming, makes this one moot.
        Closure::once_into_js(move || {
            if conn.borrow().generation == generation {
                connect(&conn);
            }
        })
    };
    bridge::set_timeout(retry.unchecked_ref(), wait);
}

impl Connection {
    /// A number no link of this page had: links opened later have larger ones.
    pub(super) fn mint(&mut self) -> u64 {
        self.minted += 1;
        self.minted
    }
}
