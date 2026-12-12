// SPDX-License-Identifier: AGPL-3.0-only
//! Escalating link-recovery policy for browser tabs returning from
//! background or sleep, and clean disconnection once the computer is gone.
//!
//! Mobile browsers (especially Chrome on Android) can wedge a Web Worker's
//! WebTransport stack after backgrounding so that every subsequent open
//! times out without reaching the sender, even though a fresh worker connects
//! immediately. This state machine decides when a tab returning to the
//! foreground should trigger a link resume, when consecutive visible
//! `"unreached"` failures should respawn the worker in place, and when to
//! stop spinning on `"Reconnecting…"` and tell the user the link was lost.
//!
//! A lost computer is not given up for good: while the page is seen, it is
//! tried again by itself ([`retry_lost_after`]), at once when the page is
//! seen again or the browser comes back online, as the reconnect button
//! does. A phone that comes back with its Wi-Fi still waking, or with a
//! wedged link worker, otherwise stayed on "lost" until the user tapped.

use crate::status;

/// Minimum time hidden before resuming an otherwise connected link on return.
pub const RESUME_AFTER_MS: f64 = 1000.0;
/// Consecutive visible `"unreached"` statuses before respawning the link
/// worker in place to clear a wedged browser WebTransport stack.
pub const RESTART_WORKER_AT: u32 = 2;
/// Consecutive visible `"unreached"` statuses before pausing the link's own
/// retries and showing a clear disconnected screen with a reconnect button
/// (after giving every route and a fresh worker a chance to recover); the
/// page tries again after [`retry_lost_after`].
pub const GIVE_UP_AT: u32 = 4;
/// Rounds of tries after the computer was lost that come every
/// [`LOST_RETRY_SOON_MS`]: each round is the wait, then the page's own
/// tries until it gives up again, so these last several minutes.
pub const LOST_SOON_ROUNDS: u32 = 20;
/// The wait between rounds of tries soon after the computer was lost, then
/// for as long as the page is seen.
pub const LOST_RETRY_SOON_MS: i32 = 4_000;
pub const LOST_RETRY_LATER_MS: i32 = 20_000;
/// How long, in milliseconds, the page looks for the computer before it
/// says what to check and offers to connect again, while it keeps looking.
pub const HELP_AFTER_MS: f64 = 10_000.0;

/// How long the page waits, in milliseconds, before trying again a computer
/// it lost, after `round` rounds of tries since it was last connected: 1 s,
/// 2 s, then [`LOST_RETRY_SOON_MS`] for [`LOST_SOON_ROUNDS`] rounds, then
/// [`LOST_RETRY_LATER_MS`] for good.
pub fn retry_lost_after(round: u32) -> i32 {
    match round {
        0 => 1_000,
        1 => 2_000,
        r if r < LOST_SOON_ROUNDS => LOST_RETRY_SOON_MS,
        _ => LOST_RETRY_LATER_MS,
    }
}

/// What the page should do in response to a link status update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    None,
    RestartWorker,
    GiveUp,
    /// Try the lost computer again after this many milliseconds, if the
    /// page is still seen and still lost then.
    RetryLost(i32),
}

/// Tracks whether the link is up, whether it stopped cleanly or timed out, and
/// how many consecutive visible `"unreached"` cycles have elapsed.
#[derive(Debug, Default)]
pub struct Recovery {
    connected: bool,
    unreached_visible: u32,
    worker_restarted: bool,
    lost: bool,
    intentional_stop: bool,
    /// Rounds of tries since the computer was lost, until it connects.
    lost_rounds: u32,
    /// Since when the page looks for the computer, in milliseconds.
    searching_since: Option<f64>,
}

impl Recovery {
    /// Returns true if returning to the foreground after `hidden_ms` should
    /// immediately poke the link side to reconnect.
    ///
    /// A tab whose link is already down resumes immediately even after a
    /// sub-second switch; a connected tab resumes once hidden for at least
    /// [`RESUME_AFTER_MS`]. Intentionally stopped sessions stay held until
    /// the user taps reconnect; a lost one is tried again instead
    /// ([`Recovery::retry`]).
    pub fn should_resume_on_visible(&self, hidden_ms: f64) -> bool {
        if self.intentional_stop || self.lost {
            return false;
        }
        !self.connected || hidden_ms >= RESUME_AFTER_MS
    }

    /// True while the overlay is showing a lost connection (cable unplugged or
    /// computer unreachable), so coming back `online` can reconnect automatically.
    pub fn is_lost(&self) -> bool {
        self.lost
    }

    /// The page tries the lost computer again: it is no longer said lost
    /// until the page gives up again, so a retry already planned, the
    /// browser coming back online and the page seen again start one try
    /// between them, not one each.
    pub fn retry(&mut self) {
        self.lost = false;
    }

    /// True while a link shows the screen.
    pub fn is_connected(&self) -> bool {
        self.connected
    }

    /// The page says, at `now`, that it looks for the computer: a link
    /// closed before it showed the screen, or after.
    pub fn searching(&mut self, now: f64) {
        self.searching_since.get_or_insert(now);
    }

    /// The user asked to connect again: the page looks afresh.
    pub fn search_again(&mut self) {
        self.searching_since = None;
    }

    /// In how many milliseconds after `now` the page should say what to
    /// check, while it looks for the computer: zero once it should.
    pub fn help_in(&self, now: f64) -> Option<f64> {
        self.searching_since
            .map(|since| (since + HELP_AFTER_MS - now).max(0.0))
    }

    /// True if the page has looked for the computer long enough at `now`
    /// to say what to check.
    pub fn help_due(&self, now: f64) -> bool {
        self.help_in(now) == Some(0.0)
    }

    /// True while the session ended deliberately (computer stopped sharing,
    /// user disconnected, replaced by another device, or pairing ended).
    pub fn is_intentionally_stopped(&self) -> bool {
        self.intentional_stop
    }

    /// Updates recovery state for an overlay status `what` and returns any
    /// escalation action to take.
    pub fn on_show(&mut self, what: &str, visible: bool, can_restart_worker: bool) -> Action {
        // The computer answered, or the link ended on purpose: the page no
        // longer looks for it.
        if !matches!(
            what,
            status::UNREACHED | status::DISCONNECTED | status::LOST
        ) {
            self.searching_since = None;
        }
        match what {
            status::HIDE => {
                self.connected = true;
                self.unreached_visible = 0;
                self.worker_restarted = false;
                self.lost = false;
                self.intentional_stop = false;
                self.lost_rounds = 0;
                Action::None
            }
            status::UNREACHED => {
                self.connected = false;
                self.lost = false;
                self.intentional_stop = false;
                if !visible {
                    return Action::None;
                }
                self.unreached_visible = self.unreached_visible.saturating_add(1);
                if can_restart_worker
                    && !self.worker_restarted
                    && self.unreached_visible >= RESTART_WORKER_AT
                {
                    self.worker_restarted = true;
                    return Action::RestartWorker;
                }
                if self.unreached_visible >= GIVE_UP_AT {
                    return Action::GiveUp;
                }
                Action::None
            }
            status::LOST => {
                self.connected = false;
                self.unreached_visible = 0;
                self.worker_restarted = false;
                self.lost = true;
                self.intentional_stop = false;
                let wait = retry_lost_after(self.lost_rounds);
                self.lost_rounds = self.lost_rounds.saturating_add(1);
                Action::RetryLost(wait)
            }
            status::STOPPED | status::REPLACED | status::UNPAIRED | status::ENDED => {
                self.connected = false;
                self.unreached_visible = 0;
                self.worker_restarted = false;
                self.lost = false;
                self.intentional_stop = true;
                self.lost_rounds = 0;
                Action::None
            }
            status::CODE | status::FAILED => {
                self.connected = false;
                self.unreached_visible = 0;
                self.lost = false;
                self.intentional_stop = false;
                Action::None
            }
            _ => {
                self.connected = false;
                self.lost = false;
                self.intentional_stop = false;
                Action::None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brief_background_resumes_immediately_when_disconnected_or_past_threshold() {
        let mut r = Recovery::default();
        assert!(r.should_resume_on_visible(100.0));
        assert_eq!(r.on_show("", true, true), Action::None);
        assert!(!r.should_resume_on_visible(300.0));
        assert!(r.should_resume_on_visible(RESUME_AFTER_MS));
        assert_eq!(r.on_show("disconnected", true, true), Action::None);
        assert!(r.should_resume_on_visible(50.0));
    }

    #[test]
    fn visible_unreached_restarts_worker_then_gives_up_instead_of_spinning_forever() {
        let mut r = Recovery::default();
        assert_eq!(r.on_show("", true, true), Action::None);
        // Hidden unreached reports never escalate.
        assert_eq!(r.on_show("unreached", false, true), Action::None);
        assert_eq!(r.on_show("unreached", false, true), Action::None);
        // First visible unreached waits one normal retry.
        assert_eq!(r.on_show("unreached", true, true), Action::None);
        // Second visible unreached respawns the wedged worker in place.
        assert_eq!(r.on_show("unreached", true, true), Action::RestartWorker);
        // Third gives the fresh worker one round to connect.
        assert_eq!(r.on_show("unreached", true, true), Action::None);
        // Fourth gives up cleanly and tells the user connection was lost.
        assert_eq!(r.on_show("unreached", true, true), Action::GiveUp);
        // Reconnecting clears all counters cleanly.
        assert_eq!(r.on_show("", true, true), Action::None);
        assert_eq!(r.on_show("unreached", true, true), Action::None);
        assert_eq!(r.on_show("unreached", true, true), Action::RestartWorker);
    }

    #[test]
    fn sender_served_http_gives_up_without_restarting_worker() {
        let mut r = Recovery::default();
        assert_eq!(r.on_show("unreached", true, false), Action::None);
        assert_eq!(r.on_show("unreached", true, false), Action::None);
        assert_eq!(r.on_show("unreached", true, false), Action::None);
        assert_eq!(r.on_show("unreached", true, false), Action::GiveUp);
    }

    #[test]
    fn desktop_stop_holds_and_lost_waits_for_a_retry() {
        let mut r = Recovery::default();
        assert_eq!(r.on_show("stopped", true, true), Action::None);
        assert!(r.is_intentionally_stopped());
        assert!(!r.is_lost());
        assert!(!r.should_resume_on_visible(10_000.0));

        assert_eq!(r.on_show("lost", true, true), Action::RetryLost(1_000));
        assert!(r.is_lost());
        assert!(!r.is_intentionally_stopped());
        assert!(!r.should_resume_on_visible(10_000.0));

        assert_eq!(r.on_show("code", true, true), Action::None);
        assert!(!r.is_lost());
        assert!(!r.is_intentionally_stopped());
    }

    #[test]
    fn a_lost_computer_is_tried_again_sooner_then_later_but_never_given_up() {
        let waits: Vec<i32> = (0..LOST_SOON_ROUNDS + 3).map(retry_lost_after).collect();
        assert_eq!(&waits[..3], &[1_000, 2_000, LOST_RETRY_SOON_MS]);
        assert!(waits[2..LOST_SOON_ROUNDS as usize]
            .iter()
            .all(|&w| w == LOST_RETRY_SOON_MS));
        assert!((3_000..=5_000).contains(&LOST_RETRY_SOON_MS));
        assert!((15_000..=30_000).contains(&LOST_RETRY_LATER_MS));
        assert_eq!(retry_lost_after(LOST_SOON_ROUNDS), LOST_RETRY_LATER_MS);
        assert_eq!(retry_lost_after(u32::MAX), LOST_RETRY_LATER_MS);
        // The soon rounds alone, without the tries in each, last minutes.
        let soon: i32 = waits[..LOST_SOON_ROUNDS as usize].iter().sum();
        assert!(soon >= 60_000, "{soon}");
    }

    #[test]
    fn after_ten_seconds_looking_for_the_computer_the_page_says_what_to_check() {
        let mut r = Recovery::default();
        assert_eq!(r.help_in(0.0), None);
        assert_eq!(r.on_show("unreached", true, true), Action::None);
        r.searching(1_000.0);
        assert_eq!(r.help_in(1_000.0), Some(HELP_AFTER_MS));
        // Later links that close do not start the wait again.
        assert_eq!(r.on_show("disconnected", true, true), Action::None);
        r.searching(6_000.0);
        assert!(!r.help_due(10_999.0));
        assert!(r.help_due(11_000.0));
        assert!(matches!(
            r.on_show("lost", true, true),
            Action::RetryLost(_)
        ));
        r.searching(12_000.0);
        assert!(r.help_due(12_000.0));
        // A tap looks afresh; the screen shown, or a code, ends the wait.
        r.search_again();
        assert!(!r.help_due(30_000.0));
        r.searching(30_000.0);
        assert_eq!(r.on_show("code", true, true), Action::None);
        assert!(!r.help_due(60_000.0));
        r.searching(60_000.0);
        assert_eq!(r.on_show("", true, true), Action::None);
        assert!(r.is_connected());
        assert_eq!(r.help_in(90_000.0), None);
    }

    #[test]
    fn each_time_the_computer_is_lost_again_the_page_waits_longer() {
        let mut r = Recovery::default();
        assert_eq!(r.on_show("", true, true), Action::None);
        let mut waits = Vec::new();
        for _ in 0..4 {
            // Lost: a retry is planned; trying clears it, and a round of
            // failed tries loses the computer again.
            match r.on_show("lost", true, true) {
                Action::RetryLost(wait) => waits.push(wait),
                other => panic!("{other:?}"),
            }
            assert!(r.is_lost());
            r.retry();
            assert!(!r.is_lost());
            assert!(r.should_resume_on_visible(0.0));
            assert_eq!(r.on_show("unreached", true, true), Action::None);
        }
        assert_eq!(
            waits,
            [1_000, 2_000, LOST_RETRY_SOON_MS, LOST_RETRY_SOON_MS]
        );
        // Connected again: the next loss starts over at once.
        assert_eq!(r.on_show("", true, true), Action::None);
        assert_eq!(r.on_show("lost", true, true), Action::RetryLost(1_000));
        // A deliberate stop is not tried again, and starts over too.
        assert_eq!(r.on_show("stopped", true, true), Action::None);
        assert_eq!(r.on_show("lost", true, true), Action::RetryLost(1_000));
    }
}
