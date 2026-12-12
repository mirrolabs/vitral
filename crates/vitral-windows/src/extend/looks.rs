// SPDX-License-Identifier: AGPL-3.0-only
//! How often the monitors are looked at while a new display appears and
//! while Windows settles its place: often at first, when it is most likely
//! to come, then at a steady pace, never in a busy loop. Each look lists the
//! monitors, which costs a few milliseconds.
//!
//! A display came back for a device in about 2.75 s with a look every
//! 300 ms and 600 ms between the two looks that found it still; the looks
//! below save 0.4 to 0.8 s of that (see the tests), the rest being Windows'.

use std::time::Duration;

/// The wait before the second look for a display that should appear.
const FIRST_LOOK: Duration = Duration::from_millis(25);
/// The longest wait between two looks.
pub const LOOK_EVERY: Duration = Duration::from_millis(100);
/// How long a new display must stay at one place to be settled.
pub const STILL_FOR: Duration = Duration::from_millis(300);

/// The waits between looks for a display that should appear:
/// [`FIRST_LOOK`], doubled each time, up to [`LOOK_EVERY`].
pub struct Backoff(Duration);

impl Default for Backoff {
    fn default() -> Self {
        Self(FIRST_LOOK)
    }
}

impl Backoff {
    /// The wait before the next look.
    pub fn next(&mut self) -> Duration {
        let wait = self.0;
        self.0 = (self.0 * 2).min(LOOK_EVERY);
        wait
    }
}

/// `place` once it stayed the same for [`STILL_FOR`], as `look` sees it
/// every [`LOOK_EVERY`] (`wait` waits), for at most `within` by `elapsed`;
/// the last place seen if `look` fails or time runs out.
pub fn settle<P: PartialEq>(
    mut place: P,
    within: Duration,
    mut look: impl FnMut() -> Option<P>,
    mut wait: impl FnMut(Duration),
    elapsed: impl Fn() -> Duration,
) -> P {
    let mut since = elapsed();
    while elapsed() < within {
        wait(LOOK_EVERY);
        let Some(seen) = look() else {
            break;
        };
        if seen != place {
            (place, since) = (seen, elapsed());
        } else if elapsed().saturating_sub(since) >= STILL_FOR {
            break;
        }
    }
    place
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const MS: Duration = Duration::from_millis(1);

    /// When the display is found, appearing `appears` after it was asked
    /// for, and then when it is settled, Windows moving it `moves` after it
    /// appeared (if it does), by a clock that only the waits move.
    fn ready(appears: Duration, moves: Option<Duration>) -> (Duration, Duration) {
        let clock = Cell::new(Duration::ZERO);
        let mut backoff = Backoff::default();
        while clock.get() < appears {
            clock.set(clock.get() + backoff.next());
        }
        let found = clock.get();
        let place_at = |t: Duration| u8::from(moves.is_some_and(|m| t >= appears + m));
        let place = settle(
            place_at(found),
            Duration::from_secs(5),
            || Some(place_at(clock.get())),
            |d| clock.set(clock.get() + d),
            || clock.get(),
        );
        assert_eq!(place, place_at(clock.get()));
        (found, clock.get())
    }

    #[test]
    fn the_looks_start_often_and_slow_to_a_steady_pace() {
        let mut backoff = Backoff::default();
        let waits: Vec<u128> = (0..6).map(|_| backoff.next().as_millis()).collect();
        assert_eq!(waits, [25, 50, 100, 100, 100, 100]);
    }

    #[test]
    fn a_display_is_found_within_a_look_of_appearing() {
        for appears in [0, 10, 60, 120, 450, 1300, 4000] {
            let (found, _) = ready(appears * MS, None);
            assert!(found >= appears * MS);
            // Before: up to 300 ms later.
            assert!(
                found - appears * MS <= LOOK_EVERY,
                "{appears} ms: {found:?}"
            );
        }
    }

    #[test]
    fn a_display_that_stays_put_is_ready_a_second_sooner() {
        // Before: found at 600 ms, then 600 ms to the look that found it
        // still: 1200 ms.
        let (found, settled) = ready(450 * MS, None);
        assert_eq!(found, 475 * MS);
        assert_eq!(settled, 775 * MS);
    }

    #[test]
    fn a_display_that_windows_moves_is_ready_once_it_stays() {
        // Windows moves the display 300 ms after it appears. Before: found
        // at 600 ms, seen moved at 1200 ms, still at 1800 ms.
        let (_, settled) = ready(450 * MS, Some(300 * MS));
        assert!(settled >= (450 + 300) * MS + STILL_FOR, "{settled:?}");
        assert!(settled <= 1100 * MS, "{settled:?}");
    }

    #[test]
    fn settling_gives_up_when_the_display_never_stays() {
        let clock = Cell::new(Duration::ZERO);
        let within = Duration::from_secs(5);
        let place = settle(
            0u32,
            within,
            || Some(clock.get().as_millis() as u32),
            |d| clock.set(clock.get() + d),
            || clock.get(),
        );
        assert!(clock.get() >= within && clock.get() < within + LOOK_EVERY * 2);
        assert_eq!(place, clock.get().as_millis() as u32);
    }
}
