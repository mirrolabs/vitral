// SPDX-License-Identifier: AGPL-3.0-only
//! Sharing that ended by itself starts again: the program that shares the
//! screen may end on an error, and the devices then come back by themselves
//! once it runs again. A program that keeps ending soon after it starts is
//! left stopped after a few tries, with what went wrong shown. Sharing
//! stopped to repair the extra screens starts again here too.

use std::time::Duration;

use super::Share;
use crate::gpus;

/// How long after the program ended it starts again.
pub const AFTER: Duration = Duration::from_secs(2);
/// A program that ran this long ended for a reason a restart may mend.
const LASTED: Duration = Duration::from_secs(30);
/// How many times in a row a program that ended soon starts again.
pub(super) const TRIES: u32 = 3;

impl Share {
    /// Repairs the extra screens once their driver stopped: sharing stops,
    /// and starts again by itself if the driver answers. If it does not,
    /// the window offers to activate the extra screens again, which asks
    /// the user's permission: never at once, as a permission prompt can be
    /// answered only at the computer, and blocks its mouse until then; a
    /// user who repaired from a phone could not answer it.
    pub fn repair(&mut self, wake: impl Fn() + Send + 'static) {
        self.stop();
        self.share_when_ready = true;
        self.find_driver(wake);
    }

    /// True while sharing ended by itself and starts again.
    pub fn starting_again(&self) -> bool {
        self.sharing
            .as_ref()
            .is_some_and(|s| s.ended.is_some() && self.restarts < TRIES)
    }

    /// Starts sharing again once it ended by itself [`wait`] ago.
    pub fn start_again(&mut self, wake: impl Fn() + Send + Clone + 'static) {
        // Asked to start before the graphics cards were known.
        if self.awaiting_cards() {
            self.start_when_cards_known(wake);
            return;
        }
        // Repaired: once the driver answers, as the user left it; if it
        // does not, the window offers to activate it again.
        if self.share_when_ready && self.sharing.is_none() {
            let Some(&answers) = self.driver.found().first() else {
                return;
            };
            self.share_when_ready = false;
            if answers {
                self.start(wake);
            }
            return;
        }
        let Some((started, ended)) = self
            .sharing
            .as_ref()
            .and_then(|s| s.ended.map(|ended| (s.started, ended)))
        else {
            return;
        };
        if ended.elapsed() < wait(self.restarts) || self.restarts >= TRIES {
            return;
        }
        let restarts = next_tries(self.restarts, ended - started);
        let gave_way = self.give_way();
        self.start(wake);
        self.restarts = restarts;
        if let (Some(said), Some(sharing)) = (gave_way, &mut self.sharing) {
            sharing.keep(said);
        }
    }

    /// Codes videos with another card once the one in use stopped the
    /// program: an Intel encoder failed inside its driver now and then,
    /// a few seconds into a video, and the program started again only to
    /// stop the same way. The choice is remembered, and can be changed
    /// back in the window. Says what changed, if anything did.
    fn give_way(&mut self) -> Option<String> {
        let sharing = self.sharing.as_ref()?;
        if !sharing.runner.crashed() {
            return None;
        }
        let stopped = gpus::card(sharing.coders.last()?);
        let found = self.gpus().to_vec();
        let instead = gpus::instead_of(&found, &stopped)?;
        self.gpu = instead + 1;
        Some(format!(
            "{}'s video encoder stopped the program: videos are coded by {} from now on",
            stopped.label, found[instead].label
        ))
    }
}

/// How long after a program that ended `tries` times in a row it starts
/// again: [`AFTER`], four times longer each time. Each start of the program that
/// extends the desktop may change the virtual monitor, which its driver
/// stops at now and then; Windows stops starting the driver after a few
/// stops close together (code 43).
fn wait(tries: u32) -> Duration {
    AFTER * 4u32.pow(tries.min(3))
}

/// The tries counted after a program that ran `lasted` ended.
fn next_tries(tries: u32, lasted: Duration) -> u32 {
    if lasted >= LASTED {
        0
    } else {
        tries + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_keeps_ending_soon_is_left_stopped() {
        let soon = Duration::from_secs(1);
        let tries = (0..TRIES).fold(0, |tries, _| next_tries(tries, soon));
        assert_eq!(tries, TRIES);
        // One that ran a while starts again however often it ended before.
        assert_eq!(next_tries(TRIES, LASTED), 0);
        // Each time later: 2, 8, then 32 s.
        assert_eq!(
            (0..3).map(wait).collect::<Vec<_>>(),
            [2, 8, 32].map(Duration::from_secs)
        );
    }
}
