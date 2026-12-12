// SPDX-License-Identifier: AGPL-3.0-only
//! When a page that lost the screen lost it to another tab of its own
//! browser, and what it does once that tab let go of the screen
//! (`page::tabs` hears the tabs): built for every target, so that it is
//! tested on every system.

/// How long after another tab said it took the screen a page that loses it
/// takes the loss to come from that tab.
pub const SAID_WITHIN_MS: f64 = 10_000.0;

/// How long a hidden page waits, in milliseconds, before it takes back the
/// screen that the tab which took it let go of. A tab reloaded lets go of it
/// and says it takes it again well within this, and keeps it: the tab the
/// user looks at keeps the screen.
pub const HIDDEN_TAKES_AFTER_MS: i32 = 1_500;

/// True if a page that lost the screen at `now` lost it to the tab that said
/// it took the screen at `said` (milliseconds).
pub fn from_tab(now: f64, said: f64) -> bool {
    now - said <= SAID_WITHIN_MS
}

/// What a page does once the tab that had the screen let go of it, as when
/// that tab was closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freed {
    /// Nothing: the page did not lose the screen to a tab.
    Keep,
    /// The page takes the screen back at once: the user looks at it.
    TakeBack,
    /// The page takes the screen back after this many milliseconds, unless
    /// another tab took it meanwhile ([`still_takes_back`]).
    TakeBackAfter(i32),
}

/// What a page that `lost_to_tab` does when the screen is freed, as it is
/// `hidden` or seen.
pub fn freed(lost_to_tab: bool, hidden: bool) -> Freed {
    match (lost_to_tab, hidden) {
        (false, _) => Freed::Keep,
        (true, false) => Freed::TakeBack,
        (true, true) => Freed::TakeBackAfter(HIDDEN_TAKES_AFTER_MS),
    }
}

/// True if a hidden page that waited ([`Freed::TakeBackAfter`]) since
/// `freed_at` still takes the screen back: it still lost it to a tab, and no
/// tab said it took the screen since, at `other_took_at` (milliseconds).
pub fn still_takes_back(lost_to_tab: bool, other_took_at: f64, freed_at: f64) -> bool {
    lost_to_tab && other_took_at < freed_at
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loss_just_after_a_tab_took_the_screen_is_to_that_tab() {
        assert!(from_tab(5_000.0, 1_000.0));
        assert!(!from_tab(20_000.0, 1_000.0));
        assert!(!from_tab(1_000.0, f64::NEG_INFINITY));
    }

    #[test]
    fn a_page_that_lost_the_screen_to_a_closed_tab_takes_it_back() {
        // Seen, at once; hidden, after a moment.
        assert_eq!(freed(true, false), Freed::TakeBack);
        assert_eq!(
            freed(true, true),
            Freed::TakeBackAfter(HIDDEN_TAKES_AFTER_MS)
        );
        // One that has the screen, or lost it to another device, keeps
        // what it has.
        assert_eq!(freed(false, false), Freed::Keep);
        assert_eq!(freed(false, true), Freed::Keep);
    }

    #[test]
    fn a_hidden_page_leaves_the_screen_to_a_tab_that_took_it_meanwhile() {
        // The tab that let go of it was closed: no tab took it since.
        assert!(still_takes_back(true, 1_000.0, 5_000.0));
        assert!(still_takes_back(true, f64::NEG_INFINITY, 5_000.0));
        // It was reloaded, and took it again.
        assert!(!still_takes_back(true, 5_400.0, 5_000.0));
        // This page took it back meanwhile, as when it was seen.
        assert!(!still_takes_back(false, 1_000.0, 5_000.0));
    }
}
