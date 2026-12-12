// SPDX-License-Identifier: AGPL-3.0-only

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::*;

/// A clock the test moves by hand.
#[derive(Clone, Default)]
struct Hands(Rc<Cell<u64>>);

impl Hands {
    fn at(start: u64) -> Self {
        Self(Rc::new(Cell::new(start)))
    }

    fn wait(&self, seconds: u64) {
        self.0.set(self.0.get() + seconds);
    }
}

impl Clock for Hands {
    fn now(&self) -> u64 {
        self.0.get()
    }
}

/// A store in memory, which the test reads.
#[derive(Clone, Default)]
struct Memory(Rc<RefCell<Option<String>>>);

impl Memory {
    fn with(usage: &Usage) -> Self {
        Self(Rc::new(RefCell::new(Some(usage.text()))))
    }

    fn usage(&self) -> Usage {
        Usage::parse(self.0.borrow().as_deref().unwrap_or(""))
    }
}

impl Store for Memory {
    fn load(&self) -> Option<String> {
        self.0.borrow().clone()
    }

    fn save(&mut self, text: &str) {
        *self.0.borrow_mut() = Some(text.to_owned());
    }
}

/// The start of the tests' time: some day in 2026.
const START: u64 = 1_780_000_000;

/// Enough use for the note.
fn used() -> Usage {
    Usage {
        sessions: SESSIONS,
        shared: SHARED,
        ..Usage::default()
    }
}

/// A support note over `usage`, at START.
fn with(usage: &Usage) -> (Support<Memory, Hands>, Memory, Hands) {
    let (store, clock) = (Memory::with(usage), Hands::at(START));
    (Support::new(store.clone(), clock.clone()), store, clock)
}

/// Devices show the screen for `seconds`, looked at every second.
fn share_for(support: &mut Support<Memory, Hands>, clock: &Hands, seconds: u64) {
    support.track(true, true);
    for _ in 0..seconds {
        clock.wait(1);
        support.track(true, true);
    }
}

#[test]
fn the_use_comes_back_as_kept() {
    let usage = Usage {
        sessions: 7,
        shared: 12_345,
        shown: Some(START),
        away_until: Some(START + LATER),
        never: true,
    };
    assert_eq!(Usage::parse(&usage.text()), usage);
    assert_eq!(Usage::parse(&Usage::default().text()), Usage::default());
    // What cannot be read keeps its default.
    let odd = Usage::parse("sessions=-3\nshared=lots\nshown=\nnever=maybe\nnoise");
    assert_eq!(odd, Usage::default());
}

#[test]
fn a_session_counts_after_five_minutes_in_a_row() {
    let (mut support, store, clock) = with(&Usage::default());
    // Four minutes, a pause without devices, four more: no session yet.
    share_for(&mut support, &clock, 4 * 60);
    support.track(true, false);
    clock.wait(600);
    share_for(&mut support, &clock, 4 * 60);
    assert_eq!(support.usage().sessions, 0);
    assert_eq!(support.usage().shared, 8 * 60);
    // The pause wrote the time down.
    assert_eq!(store.usage().shared, 4 * 60);
    // One more minute in a row counts the session, once.
    share_for(&mut support, &clock, 60 + 3600);
    assert_eq!(store.usage().sessions, 1);
    // A new session counts again.
    support.track(false, false);
    share_for(&mut support, &clock, LONG_ENOUGH);
    assert_eq!(support.usage().sessions, 2);
    assert_eq!(support.usage().shared, 8 * 60 + 60 + 3600 + LONG_ENOUGH);
}

#[test]
fn time_away_from_the_clock_counts_little() {
    let (mut support, _, clock) = with(&Usage::default());
    support.track(true, true);
    // A clock set forward a day, or a computer that slept: a minute.
    clock.wait(DAY);
    support.track(true, true);
    assert_eq!(support.usage().shared, 60);
    // Time without devices counts nothing.
    support.track(true, false);
    clock.wait(3600);
    support.track(true, false);
    support.track(true, true);
    assert_eq!(support.usage().shared, 60);
}

#[test]
fn the_time_shared_is_kept_on_the_way_out() {
    let (mut support, store, clock) = with(&Usage::default());
    share_for(&mut support, &clock, 90);
    assert_eq!(store.usage().shared, 0);
    drop(support);
    assert_eq!(store.usage().shared, 90);
}

#[test]
fn the_note_waits_for_enough_use() {
    let few = Usage {
        sessions: SESSIONS - 1,
        shared: 100 * SHARED,
        ..Usage::default()
    };
    let short = Usage {
        sessions: 100,
        shared: SHARED - 1,
        ..Usage::default()
    };
    for usage in [Usage::default(), few, short] {
        assert!(!with(&usage).0.note(true), "{usage:?}");
    }
    let (mut support, store, _) = with(&used());
    assert!(support.note(true));
    assert_eq!(store.usage().shown, Some(START));
}

#[test]
fn the_note_reaches_its_thresholds_by_use() {
    let almost = Usage {
        sessions: SESSIONS - 1,
        shared: SHARED - LONG_ENOUGH,
        ..Usage::default()
    };
    let (mut support, _, clock) = with(&almost);
    assert!(!support.note(true));
    share_for(&mut support, &clock, LONG_ENOUGH);
    support.track(true, false);
    assert!(support.note(true));
}

#[test]
fn never_while_devices_show_the_screen() {
    let (mut support, store, clock) = with(&used());
    support.track(true, true);
    assert!(!support.note(false));
    assert_eq!(store.usage().shown, None);
    // Shown once no device shows the screen; it stays while none does.
    support.track(true, false);
    assert!(support.note(true));
    clock.wait(60);
    assert!(support.note(true));
    // A device that connects takes it away, and it does not come back
    // when the device leaves.
    support.track(true, true);
    assert!(!support.note(false));
    support.track(true, false);
    assert!(!support.note(true));
    // Nor while sharing stopped and started again the same day.
    support.track(false, false);
    support.track(true, false);
    assert!(!support.note(true));
}

#[test]
fn at_most_once_every_thirty_days() {
    let (mut support, store, clock) = with(&used());
    assert!(support.note(true));
    // Left unanswered, then the application closes.
    drop(support);
    clock.wait(BETWEEN - 1);
    let mut again = Support::new(store.clone(), clock.clone());
    assert!(!again.note(true));
    clock.wait(1);
    assert!(again.note(true));
    assert_eq!(store.usage().shown, Some(START + BETWEEN));
}

#[test]
fn not_now_keeps_it_away_thirty_days() {
    let (mut support, store, clock) = with(&used());
    assert!(support.note(true));
    support.answer(Answer::NotNow);
    assert!(!support.note(true));
    assert_eq!(store.usage().away_until, Some(START + LATER));
    clock.wait(LATER - 1);
    assert!(!support.note(true));
    clock.wait(1);
    assert!(support.note(true));
}

#[test]
fn support_keeps_it_away_a_hundred_and_eighty_days() {
    let (mut support, store, clock) = with(&used());
    assert!(support.note(true));
    support.answer(Answer::Support);
    assert!(!support.note(true));
    clock.wait(BETWEEN);
    assert!(!support.note(true));
    clock.wait(THANKED - BETWEEN - 1);
    assert!(!support.note(true));
    clock.wait(1);
    assert!(support.note(true));
    assert_eq!(store.usage().shown, Some(START + THANKED));
}

#[test]
fn support_from_the_menu_counts_too() {
    let (mut support, _, clock) = with(&used());
    support.answer(Answer::Support);
    clock.wait(THANKED - 1);
    assert!(!support.note(true));
}

#[test]
fn dont_show_again_is_for_good() {
    let (mut support, store, clock) = with(&used());
    assert!(support.note(true));
    support.answer(Answer::Never);
    assert!(store.usage().never);
    for _ in 0..10 {
        clock.wait(365 * DAY);
        assert!(!support.note(true));
    }
    // Kept from one run to the next.
    let mut again = Support::new(store.clone(), clock.clone());
    share_for(&mut again, &clock, 3600);
    again.track(true, false);
    assert!(!again.note(true));
}

#[test]
fn a_clock_set_back_keeps_it_away() {
    let (mut support, _, clock) = with(&used());
    assert!(support.note(true));
    support.answer(Answer::NotNow);
    clock.0.set(START - DAY);
    assert!(!support.note(true));
}
