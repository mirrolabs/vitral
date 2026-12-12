// SPDX-License-Identifier: AGPL-3.0-only
//! The graphics card sharing starts with: the one set in the window, or in
//! Automatic mode the one [`crate::auto_card`] chooses among the cards whose
//! encoders the sender lists. That list is asked for in the background when
//! the window opens and takes up to several seconds after the computer
//! starts, so sharing asked for before it comes waits for it rather than
//! leaving the choice to Windows. A list that lacks a card the system lists
//! (asked before that card's driver was ready) is asked for again, once.

use std::time::{Duration, Instant};

use super::{Sender, Share};
use crate::asking::Asking;
use crate::auto_card::{self, Choice, Why};
use crate::gpu_preference;
use crate::gpus::{self, Gpu};
use crate::runner;

/// How long sharing waits for the cards before it starts without them.
const WAIT_AT_MOST: Duration = Duration::from_secs(20);
/// How often the window looks again while it waits.
pub const LOOK_AGAIN: Duration = Duration::from_millis(250);

impl Share {
    /// Starts asking the sender which graphics cards encode video here, in
    /// the background; `wake` redraws the window when it answers.
    pub fn find_gpus(&mut self, wake: impl Fn() + Send + 'static) {
        let program = runner::locate(Sender::HERE.program());
        self.gpus = Asking::start(program, "--list-video-encoders", gpus::read, wake);
    }

    /// The graphics cards that encode video here, as far as known.
    pub fn gpus(&mut self) -> &[Gpu] {
        let cards = self.gpus.found();
        if !cards.is_empty() {
            if let Some(wanted) = self.remembered_gpu.take() {
                // A card no longer here leaves the choice automatic.
                self.gpu = cards
                    .iter()
                    .position(|c| c.value == wanted)
                    .map_or(0, |i| i + 1);
            }
        }
        self.gpus.found()
    }

    /// True while sharing waits for the cards to be known, to start then
    /// ([`Share::start_when_cards_known`]).
    pub fn awaiting_cards(&self) -> bool {
        self.cards_awaited.is_some()
    }

    /// Gives up a start that waits for the cards.
    pub fn cancel_start(&mut self) {
        self.cards_awaited = None;
    }

    /// Starts sharing once the cards are known, if it waits for them.
    pub(super) fn start_when_cards_known(&mut self, wake: impl Fn() + Send + Clone + 'static) {
        if self.cards_awaited.is_some() {
            self.start(wake);
        }
    }

    /// True if sharing waits for the cards before it starts: in Automatic
    /// mode, while the sender still lists their encoders, for at most
    /// [`WAIT_AT_MOST`].
    pub(super) fn awaits_cards(&mut self, wake: impl Fn() + Send + 'static) -> bool {
        // A card remembered is set once the cards are known.
        let _ = self.gpus();
        if self.gpu != 0 {
            self.cards_awaited = None;
            return false;
        }
        let since = *self.cards_awaited.get_or_insert_with(Instant::now);
        if since.elapsed() >= WAIT_AT_MOST {
            self.cards_awaited = None;
            return false;
        }
        if !self.gpus.is_pending()
            && !self.cards_asked_again
            && auto_card::missing(self.gpus.found(), &gpu_preference::adapters())
        {
            self.cards_asked_again = true;
            self.find_gpus(wake);
        }
        if self.gpus.is_pending() {
            return true;
        }
        self.cards_awaited = None;
        false
    }

    /// The card to start with, and the line that says why, for the log.
    pub(super) fn card_for_start(&mut self) -> (Option<Gpu>, String) {
        let pending = self.gpus.is_pending();
        let set = self.gpu.checked_sub(1);
        let found = self.gpus.found().to_vec();
        let power = gpu_preference::power();
        let choice = match set.and_then(|i| found.get(i)) {
            Some(card) => Choice {
                card: Some(card),
                why: Why::Set,
            },
            None => auto_card::choose(&found, power),
        };
        let adapters = gpu_preference::adapters();
        let said = auto_card::described(&choice, power, &adapters, &found, pending);
        (choice.card.cloned(), said)
    }
}
