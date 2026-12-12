// SPDX-License-Identifier: AGPL-3.0-only
//! Removing the screens of devices that stayed disconnected, for the
//! senders that add a monitor per device (`vitral-display`,
//! `vitral-windows`).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::split::Extra;

/// A screen served to one device, as [`reap_idle`] sees it.
pub trait DeviceScreen {
    /// How long the screen has been unused without a break, if it is
    /// unused now. Starts or ends that count.
    fn idle_for(&mut self, now: Instant) -> Option<Duration>;
    /// True if no receiver uses the screen.
    fn unused(&self) -> bool;
}

/// Removes, with `remove`, the screens of every device whose main screen in
/// `screens` has been unused for `after` or longer, and whose other screens
/// in `extra` are unused too; says so in the log, for `program`.
///
/// `on_idle` runs for every device whose main screen is unused, removed or
/// not, once every main screen was asked ([`DeviceScreen::idle_for`]):
/// `vitral-windows` gives such a device's main display back there.
pub fn reap_idle<S: DeviceScreen>(
    program: &str,
    screens: &mut HashMap<String, S>,
    extra: &mut Extra<S>,
    now: Instant,
    after: Duration,
    mut on_idle: impl FnMut(&str),
    mut remove: impl FnMut(&str, &mut HashMap<String, S>, &mut Extra<S>),
) {
    // First every device whose main screen is unused, then, of those, the
    // ones to remove.
    let idle: Vec<(String, Duration)> = screens
        .iter_mut()
        .filter_map(|(device, main)| Some((device.clone(), main.idle_for(now)?)))
        .collect();
    for (device, _) in &idle {
        on_idle(device);
    }
    let stale: Vec<String> = idle
        .into_iter()
        .filter(|(device, idle)| *idle >= after && extra.of(device).all(S::unused))
        .map(|(device, _)| device)
        .collect();
    for device in stale {
        say!(
            program,
            "device {device} stayed disconnected for {} s; removing its virtual display",
            after.as_secs()
        );
        remove(&device, screens, extra);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    /// What the screens were asked and what was done, in order.
    type Events = Rc<RefCell<Vec<String>>>;

    /// A screen unused for `idle`, or in use if `None`, which records when
    /// it is asked.
    struct Fake {
        name: String,
        idle: Option<Duration>,
        events: Events,
    }

    impl DeviceScreen for Fake {
        fn idle_for(&mut self, _now: Instant) -> Option<Duration> {
            self.events
                .borrow_mut()
                .push(format!("asked {}", self.name));
            self.idle
        }
        fn unused(&self) -> bool {
            self.idle.is_some()
        }
    }

    #[test]
    fn idle_devices_are_told_once_every_screen_was_asked() {
        let events = Events::default();
        let screen = |name: &str, idle: Option<u64>| Fake {
            name: name.to_owned(),
            idle: idle.map(Duration::from_secs),
            events: Rc::clone(&events),
        };
        let mut screens = HashMap::from([
            ("gone".to_owned(), screen("gone", Some(20))),
            ("away".to_owned(), screen("away", Some(3))),
            ("here".to_owned(), screen("here", None)),
            ("split".to_owned(), screen("split", Some(20))),
        ]);
        let mut extra = Extra::default();
        // A device whose other screen is still shown keeps its screens.
        extra
            .screen_for("split", 1, || Ok(screen("split 1", None)))
            .unwrap();
        reap_idle(
            "test",
            &mut screens,
            &mut extra,
            Instant::now(),
            Duration::from_secs(15),
            |device| events.borrow_mut().push(format!("idle {device}")),
            |device, screens, _| {
                screens.remove(device);
                events.borrow_mut().push(format!("removed {device}"));
            },
        );
        let events = events.borrow();
        let (asked, rest) = events.split_at(4);
        assert!(asked.iter().all(|e| e.starts_with("asked ")), "{events:?}");
        let (idle, removed) = rest.split_at(3);
        let mut idle = idle.to_vec();
        idle.sort();
        assert_eq!(idle, ["idle away", "idle gone", "idle split"]);
        assert_eq!(removed, ["removed gone"]);
        let mut left: Vec<&String> = screens.keys().collect();
        left.sort();
        assert_eq!(left, ["away", "here", "split"]);
    }
}
