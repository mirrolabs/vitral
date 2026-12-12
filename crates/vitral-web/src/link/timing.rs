// SPDX-License-Identifier: AGPL-3.0-only
//! The steps of showing the screen, noted as the link reaches them and said
//! to the sender with the first picture of each link ([`crate::startup`]).

use super::Connection;
use crate::bridge;
use crate::socket::Target;
use crate::startup;

impl Connection {
    /// The link side reached step `what`.
    pub(super) fn step(&mut self, what: &str) {
        self.startup.step(what, bridge::epoch());
    }

    /// A link to the current target started `at` ([`bridge::epoch`]).
    pub(super) fn link_started(&mut self, at: f64) {
        let to = match &self.target {
            Target::WebTransport(url, _) | Target::WebSocket(url) => startup::place(url),
        };
        self.startup.link(&to, at);
    }

    /// The link's picture showed: how long it took goes to the sender.
    pub(crate) fn picture_shown(&mut self) {
        let notes = self.startup.picture(bridge::epoch());
        self.health.notes.extend(notes);
    }
}
