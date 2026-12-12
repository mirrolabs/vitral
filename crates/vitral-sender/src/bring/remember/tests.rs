// SPDX-License-Identifier: AGPL-3.0-only

use std::sync::{Arc, Mutex, OnceLock};

use super::*;
use crate::Result;

struct FakeDesktop {
    moves: Mutex<Vec<(u64, String)>>,
    fail_until: Mutex<usize>,
}

impl FakeDesktop {
    fn new(fail_until: usize) -> Self {
        Self {
            moves: Mutex::new(Vec::new()),
            fail_until: Mutex::new(fail_until),
        }
    }
}

impl Desktop for FakeDesktop {
    fn monitors(&self) -> Result<Vec<Monitor>> {
        Ok(Vec::new())
    }
    fn windows(&self) -> Result<Vec<Window>> {
        Ok(Vec::new())
    }
    fn bring(&self, key: u64, monitor: &str) -> Result<()> {
        let mut left = self.fail_until.lock().unwrap();
        if *left > 0 {
            *left -= 1;
            return Err("monitor not ready yet".into());
        }
        self.moves.lock().unwrap().push((key, monitor.to_owned()));
        Ok(())
    }
}

fn win(key: u64, monitor: Option<&str>, minimized: bool) -> Window {
    Window {
        key,
        title: format!("w{key}"),
        app: "app".into(),
        monitor: monitor.map(str::to_owned),
        minimized,
        elevated: false,
    }
}

fn mon(key: &str) -> Monitor {
    Monitor {
        key: key.to_owned(),
        name: key.to_owned(),
        primary: false,
    }
}

#[test]
fn saves_live_non_minimized_windows_and_restores_bottom_to_top() {
    let mut rem = Remember::default();
    let before = vec![
        win(10, Some("Meta-0"), false), // topmost
        win(20, Some("eDP-1"), false),  // other monitor
        win(30, Some("Meta-0"), true),  // minimized -> skipped
        win(40, Some("Meta-0"), false), // behind 10
    ];
    assert_eq!(rem.save("phone", 0, "Meta-0", &before), 2);

    let connector = Arc::new(OnceLock::new());
    let lookup: Monitored = {
        let c = Arc::clone(&connector);
        Arc::new(move || c.get().cloned())
    };
    let t0 = Instant::now();
    assert!(rem.schedule("phone", 0, lookup, t0));
    // Connector not discovered yet.
    assert!(rem.take_ready(t0).is_empty());

    // Connector appears, but monitor is not yet listed by desktop.
    let _ = connector.set("Meta-0".into());
    let ready = rem.take_ready(t0 + Duration::from_secs(1));
    assert_eq!(ready.len(), 1);
    let desktop = FakeDesktop::new(0);
    let after = vec![win(10, Some("eDP-1"), false), win(40, Some("eDP-1"), false)];
    assert!(matches!(
        apply(
            &desktop,
            &ready[0],
            &[mon("eDP-1")],
            &after,
            &BTreeSet::new()
        ),
        Outcome::Retry
    ));

    // Monitor appears -> restores 40 first, then 10 (preserving focus on 10).
    let outcome = apply(
        &desktop,
        &ready[0],
        &[mon("eDP-1"), mon("Meta-0")],
        &after,
        &BTreeSet::new(),
    );
    assert!(matches!(outcome, Outcome::Done { restored: 2 }));
    assert_eq!(
        *desktop.moves.lock().unwrap(),
        vec![(40, "Meta-0".into()), (10, "Meta-0".into())]
    );
    rem.finish(&ready[0].slot);
    assert!(!rem.has_pending());
}

#[test]
fn skips_closed_minimized_and_windows_on_another_devices_monitor() {
    let mut rem = Remember::default();
    let before = vec![
        win(1, Some("Meta-0"), false), // will be closed
        win(2, Some("Meta-0"), false), // will be minimized while away
        win(3, Some("Meta-0"), false), // moved to tablet's Meta-1 while away
        win(4, Some("Meta-0"), false), // still on eDP-1 -> should restore
    ];
    assert_eq!(rem.save("phone", 0, "Meta-0", &before), 4);
    let now = Instant::now();
    assert!(rem.schedule("phone", 0, Arc::new(|| Some("Meta-0".into())), now));
    let ready = rem.take_ready(now);
    let desktop = FakeDesktop::new(0);
    let after = vec![
        win(2, Some("eDP-1"), true),
        win(3, Some("Meta-1"), false),
        win(4, Some("eDP-1"), false),
    ];
    let owned = BTreeSet::from(["Meta-1".to_owned()]);
    let outcome = apply(
        &desktop,
        &ready[0],
        &[mon("eDP-1"), mon("Meta-0"), mon("Meta-1")],
        &after,
        &owned,
    );
    assert!(matches!(outcome, Outcome::Done { restored: 1 }));
    assert_eq!(*desktop.moves.lock().unwrap(), vec![(4, "Meta-0".into())]);
}

#[test]
fn retries_when_bring_fails_before_monitor_manager_catches_up() {
    let mut rem = Remember::default();
    rem.save("phone", 0, "Meta-0", &[win(7, Some("Meta-0"), false)]);
    let now = Instant::now();
    rem.schedule("phone", 0, Arc::new(|| Some("Meta-0".into())), now);
    let ready = rem.take_ready(now);
    let desktop = FakeDesktop::new(1);
    let after = vec![win(7, Some("eDP-1"), false)];
    let mons = vec![mon("eDP-1"), mon("Meta-0")];
    assert!(matches!(
        apply(&desktop, &ready[0], &mons, &after, &BTreeSet::new()),
        Outcome::Retry
    ));
    assert!(matches!(
        apply(&desktop, &ready[0], &mons, &after, &BTreeSet::new()),
        Outcome::Done { restored: 1 }
    ));
}

#[test]
fn disconnect_during_pending_restore_preserves_saved_windows_and_forget_clears_them() {
    let mut rem = Remember::default();
    assert_eq!(
        rem.save("phone", 0, "Meta-0", &[win(5, Some("Meta-0"), false)]),
        1
    );
    let now = Instant::now();
    assert!(rem.schedule("phone", 0, Arc::new(|| None), now));
    // Disconnected again before Meta-0 appeared -> keep saved window 5.
    assert_eq!(rem.save("phone", 0, "Meta-0", &[]), 1);
    assert!(!rem.has_pending());
    assert!(rem.schedule("phone", 0, Arc::new(|| Some("Meta-0".into())), now));

    // Explicit off/unplug/forget clears everything.
    rem.forget("phone");
    assert!(!rem.has_pending());
    assert!(!rem.schedule("phone", 0, Arc::new(|| Some("Meta-0".into())), now));
}

#[test]
fn delayed_schedule_waits_for_settle_before_restoring_after_scale() {
    let mut rem = Remember::default();
    assert_eq!(
        rem.save("phone", 0, "Meta-0", &[win(9, Some("Meta-0"), false)]),
        1
    );
    let t0 = Instant::now();
    let delay = Duration::from_millis(300);
    assert!(rem.schedule_after("phone", 0, Arc::new(|| Some("Meta-0".into())), t0, delay));
    assert!(rem.take_ready(t0).is_empty());
    assert!(rem.take_ready(t0 + Duration::from_millis(200)).is_empty());
    assert_eq!(
        rem.next_due(t0 + Duration::from_millis(200)),
        Some(Duration::from_millis(100))
    );
    let ready = rem.take_ready(t0 + delay);
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].keys, vec![9]);
    assert_eq!(rem.next_due(t0 + delay), None);

    // Delayed live-reconfig restore returns a window even if Mutter displaced
    // it onto an owned virtual monitor (e.g. primary-display index swap).
    let desktop = FakeDesktop::new(0);
    let displaced = vec![win(9, Some("Meta-1"), false)];
    let owned = BTreeSet::from(["Meta-1".to_owned()]);
    let outcome = apply(
        &desktop,
        &ready[0],
        &[mon("Meta-0"), mon("Meta-1")],
        &displaced,
        &owned,
    );
    assert!(matches!(outcome, Outcome::Done { restored: 1 }));
    assert_eq!(*desktop.moves.lock().unwrap(), vec![(9, "Meta-0".into())]);
}
