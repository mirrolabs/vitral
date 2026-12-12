// SPDX-License-Identifier: AGPL-3.0-only
//! A new link opened beside one that went silent, and which of the two the
//! page keeps.
//!
//! A link that brings nothing for [`STALLED_MS`] while the page runs is not
//! closed at once. The page opens a new link beside it, at the moment and to
//! the route it would have opened one in its place, and keeps reading the
//! old link meanwhile. The page keeps:
//!
//! 1. the old link, if it brings data again before the new link's session
//!    fails, or within [`GRACE_MS`] of the new link's session opening: a
//!    stall that heals by itself, as a phone's Wi-Fi that dozed, then costs
//!    no handshake and no new first picture, and the sender keeps its
//!    session;
//! 2. the new link, if the old link is still silent [`GRACE_MS`] after the
//!    new link's session opened;
//! 3. neither, if the new link's session fails while the old link is still
//!    silent: the page links again as after any link that failed.
//!
//! The new link is the session a link opened in place of the old one would
//! have started, so a sender that is gone is found as soon as before, and
//! Chrome counts no more sessions against the page ([`crate::throttle`]).
//! Its session is held once it opens, before its stream, so that the sender
//! starts no link for one the page closes; a session closed once it opened
//! is no failure for Chrome.
//!
//! A healthy link is never silent this long: the sender sends a frame at
//! least every 50 ms while its frames are acknowledged, and holds them only
//! while it waits for acknowledgements, which take a round trip.

pub(crate) use crate::health::STALLED_MS;

/// How long the old link may stay silent once the new link's session
/// opened, in milliseconds.
///
/// The new session opening shows that the network carries packets again.
/// The old link's transport resends what the stall lost when its
/// retransmission timer fires, which backs off while the stall lasts. In
/// stalls of 2 to 5 s made by dropping every packet, the old link answered
/// 0.05 to 0.9 s after the network came back (`scripts/short-stall-test.cjs`).
/// A link still silent after this is dead, and the new link takes over.
pub(crate) const GRACE_MS: f64 = 1000.0;

/// Which link the page keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Choice {
    /// The old link, which answered again: the new link is closed.
    Old,
    /// The new link, in place of the old link, which is closed. A new link
    /// whose session failed is then handled as any link that failed.
    New,
}

/// A new link opened beside a silent one, at `began` (milliseconds, by the
/// page's clock), and when its session opened.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Beside {
    pub(crate) began: f64,
    opened: Option<f64>,
}

impl Beside {
    pub(crate) fn new(began: f64) -> Self {
        Self {
            began,
            opened: None,
        }
    }

    /// True if the old link, which last brought data at `arrived`, brought
    /// data since the new link began and is not silent again at `now`.
    fn answered(&self, arrived: f64, now: f64) -> bool {
        arrived >= self.began && now - arrived < STALLED_MS
    }

    /// The new link's session opened at `now`, the old link having last
    /// brought data at `arrived`: the old link if it answered, else nothing
    /// yet, the old link given [`GRACE_MS`] ([`Beside::waited`]).
    pub(crate) fn opened(&mut self, arrived: f64, now: f64) -> Option<Choice> {
        self.opened = Some(now);
        self.answered(arrived, now).then_some(Choice::Old)
    }

    /// The new link's session failed at `now`, the old link having last
    /// brought data at `arrived`: the old link if it answered, else the new
    /// link, as any link that failed.
    pub(crate) fn failed(&self, arrived: f64, now: f64) -> Choice {
        if self.answered(arrived, now) {
            Choice::Old
        } else {
            Choice::New
        }
    }

    /// Run by the page's timer at `now` while the new link is open and
    /// held, the old link having last brought data at `arrived`: the old
    /// link once it answered, the new link once the old one stayed silent
    /// for [`GRACE_MS`] since then; nothing while the new link's session is
    /// still opening, or the grace runs.
    pub(crate) fn waited(&self, arrived: f64, now: f64) -> Option<Choice> {
        let opened = self.opened?;
        if self.answered(arrived, now) {
            Some(Choice::Old)
        } else if now - opened >= GRACE_MS {
            Some(Choice::New)
        } else {
            None
        }
    }

    /// What the page says to the sender when it keeps `choice` at `now`.
    pub(crate) fn note(&self, choice: Choice, now: f64) -> String {
        let after = |at: f64| (at - self.began).max(0.0) / 1000.0;
        match (choice, self.opened) {
            (Choice::Old, Some(at)) => format!(
                "the link answered again: the new link beside it, open after {:.1} s, is closed",
                after(at)
            ),
            (Choice::Old, None) => format!(
                "the link answered again: the new link beside it failed after {:.1} s",
                after(now)
            ),
            (Choice::New, Some(at)) => format!(
                "the link stayed silent after a new link opened beside it, {:.1} s after it \
                 began: the new link takes over",
                after(at)
            ),
            (Choice::New, None) => format!(
                "the link stayed silent and the new link beside it failed after {:.1} s: both \
                 are closed",
                after(now)
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_that_answers_before_the_new_one_opens_is_kept() {
        // Silent since 10 s; the new link began at 11.5 s.
        let mut b = Beside::new(11_500.0);
        // Nothing while the new link's session opens.
        assert_eq!(b.waited(10_000.0, 11_650.0), None);
        // Data arrived at 12 s, before the new link opened at 12.1 s.
        assert_eq!(b.opened(12_000.0, 12_100.0), Some(Choice::Old));
        assert_eq!(
            b.note(Choice::Old, 12_100.0),
            "the link answered again: the new link beside it, open after 0.6 s, is closed"
        );
        // Or before it failed, 4 s later, the link busy since.
        assert_eq!(b.failed(15_400.0, 15_500.0), Choice::Old);
        // Data that arrived the moment it began counts.
        assert_eq!(b.failed(11_500.0, 11_600.0), Choice::Old);
    }

    #[test]
    fn a_link_that_answers_within_the_grace_is_kept() {
        let mut b = Beside::new(11_500.0);
        assert_eq!(b.opened(10_000.0, 12_000.0), None);
        assert_eq!(b.waited(10_000.0, 12_150.0), None);
        assert_eq!(b.waited(12_900.0, 12_950.0), Some(Choice::Old));
    }

    #[test]
    fn a_link_silent_through_the_grace_gives_way_to_the_new_one() {
        let mut b = Beside::new(11_500.0);
        // Nothing since 10 s: the new link opened at 11.6 s.
        assert_eq!(b.opened(10_000.0, 11_600.0), None);
        assert_eq!(b.waited(10_000.0, 11_600.0 + GRACE_MS - 1.0), None);
        assert_eq!(b.waited(10_000.0, 11_600.0 + GRACE_MS), Some(Choice::New));
        // Never anything at all.
        let mut b = Beside::new(11_500.0);
        assert_eq!(b.opened(0.0, 11_600.0), None);
        assert_eq!(b.waited(0.0, 12_600.0), Some(Choice::New));
    }

    #[test]
    fn a_link_silent_when_the_new_one_fails_gives_way_to_both() {
        let b = Beside::new(11_500.0);
        assert_eq!(b.failed(10_000.0, 15_500.0), Choice::New);
        // Data at 12 s, then nothing for STALLED_MS when the new link
        // failed.
        assert_eq!(b.failed(12_000.0, 12_000.0 + STALLED_MS), Choice::New);
        assert_eq!(b.failed(12_000.0, 12_000.0 + STALLED_MS - 1.0), Choice::Old);
    }

    #[test]
    fn each_outcome_is_said() {
        let b = Beside::new(1_000.0);
        assert_eq!(
            b.note(Choice::Old, 1_300.0),
            "the link answered again: the new link beside it failed after 0.3 s"
        );
        assert_eq!(
            b.note(Choice::New, 5_100.0),
            "the link stayed silent and the new link beside it failed after 4.1 s: both are closed"
        );
        let mut b = Beside::new(1_000.0);
        b.opened(0.0, 1_200.0);
        assert_eq!(
            b.note(Choice::Old, 1_400.0),
            "the link answered again: the new link beside it, open after 0.2 s, is closed"
        );
        assert_eq!(
            b.note(Choice::New, 1_600.0),
            "the link stayed silent after a new link opened beside it, 0.2 s after it began: \
             the new link takes over"
        );
        b.opened(0.0, 9e9);
        assert!(b.note(Choice::Old, 9e9).len() <= vitral_proto::MAX_TEXT);
    }
}
