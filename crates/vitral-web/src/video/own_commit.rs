// SPDX-License-Identifier: AGPL-3.0-only
//! A decoded picture goes to the page at its own frame's commit, before
//! the frame that follows is applied ([`crate::page_wait`]).

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use super::later;
use crate::bridge;
use crate::link::Connection;
use crate::page_wait::WAIT_MS;

impl Connection {
    /// Hands the page the decoded pictures held, before the next message is
    /// applied. Returns true if the messages that follow must wait for the
    /// page, which has not shown the picture before yet.
    ///
    /// Nothing is drawn inside a frame, whose commit has not come: the
    /// picture held then belongs to that frame or goes with it.
    pub(crate) fn held_picture_waits(&mut self) -> bool {
        if self.film.catching_up {
            // The link side catches up: the page gets the picture of a
            // later frame, with the exact pixels of that frame, and nothing
            // of the frames between.
            self.page_wait.end();
            return false;
        }
        if self.page_wait.waiting() {
            return true;
        }
        if self.in_frame || self.held_pictures.is_empty() {
            return false;
        }
        self.draw();
        let Some(picture) = self.held_pictures.iter().map(|(&l, p)| (l, p.1)).next() else {
            return false;
        };
        if !self.page_wait.begin(picture) {
            return false;
        }
        let this = self.this.clone();
        let give_up = Closure::once_into_js(move || {
            later(&this, move |c| {
                if c.page_wait.timed_out(picture) {
                    c.resume();
                }
            });
        });
        bridge::set_timeout(give_up.unchecked_ref(), WAIT_MS);
        true
    }

    /// The page drew or showed what it was given: the pictures held go, and
    /// the messages that waited for the page with them go on.
    pub(crate) fn page_caught_up(&mut self) {
        if !self.page_wait.waiting() {
            return;
        }
        if self.waiting.is_none() {
            self.draw();
        }
        if self.held_pictures.is_empty() && self.page_wait.end() {
            self.resume();
        }
    }
}
