// SPDX-License-Identifier: AGPL-3.0-only
//! The desk a program's screens share: what the desktop listed last, as the
//! devices have it ([`Published`]), and the thread that looks again, moves
//! windows, and wakes the screens when the list changed.
//!
//! The desktop is looked at every [`LOOK_EVERY`] while a screen asks for the
//! list (a device that takes it is connected), and at once when a device
//! asks for it or a window was moved. A desktop that does not answer, such
//! as GNOME without Vitral's extension, is asked again every
//! [`TRY_AGAIN`]; devices that connect meanwhile are not offered the list.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::thread;
use std::time::{Duration, Instant};

use vitral_transport::log_lines;

use super::ids::Ids;
use super::remember::{self, Remember};
use super::settle::Settle;
use super::{Desktop, Monitor, Monitored, Window};

/// How often the desktop is looked at while a device takes the list.
pub const LOOK_EVERY: Duration = Duration::from_millis(300);
/// How long the list is looked after once a screen last asked for it.
const WANTED_FOR: Duration = Duration::from_secs(2);
/// How often a desktop that does not answer is asked again.
const TRY_AGAIN: Duration = Duration::from_secs(5);
/// How long a device is said to show a monitor once its screen last said.
const SHOWN_FOR: Duration = Duration::from_secs(3);
/// The most moves waiting: a device that asks faster waits for none.
const MOST_MOVES: usize = 8;

/// The list the devices have: the monitors, the windows with the
/// identifiers devices know them by, which devices show each monitor (by
/// key) and which monitors a device extends the desktop onto, the monitor
/// where a text field has the keyboard, and what each device chose for its
/// own screen (by fingerprint).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Published {
    pub monitors: Vec<Monitor>,
    pub windows: Vec<(u32, Window)>,
    pub showing: BTreeMap<String, Vec<String>>,
    pub owned: BTreeSet<String>,
    pub focus: Option<String>,
    pub chosen: BTreeMap<String, Chosen>,
}

/// What a device chose for its own screen: its scale in percent (`None`
/// for the sender's choice for its kind of device), and whether it is the
/// main display.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Chosen {
    pub scale: Option<u32>,
    pub primary: bool,
}

/// The desktop's monitors and windows, as last looked at.
type Listing = (Vec<Monitor>, Vec<(u32, Window)>);

/// A device's screen, the monitor it shows, and whether it extends the
/// desktop onto it.
struct Showing {
    name: String,
    monitor: String,
    extends: bool,
    said: Instant,
}

#[derive(Default)]
struct State {
    ids: Ids,
    published: Arc<Published>,
    settle: Settle<Listing>,
    /// Until when a screen wants the list looked after.
    wanted_until: Option<Instant>,
    /// A device asked for the list, or a window moved: look now, send now.
    asked: bool,
    /// Windows to move, by identifier, and the monitor each goes to.
    moves: Vec<(u32, String)>,
    /// The monitor each device shows, by the device's fingerprint.
    showing: HashMap<String, Showing>,
    /// What each device chose for its own screen.
    chosen: BTreeMap<String, Chosen>,
    /// Whether the last look found a text field focused nowhere.
    unfocused: bool,
    /// When a desktop that did not answer was last asked.
    tried: Option<Instant>,
    /// What wakes the screens when the list changed.
    watchers: Vec<Weak<dyn Fn() + Send + Sync>>,
    /// Windows remembered when a device's virtual screen timed out.
    remember: Remember,
}

impl State {
    fn owned_monitors(&self) -> BTreeSet<String> {
        self.showing
            .values()
            .filter(|s| s.extends)
            .map(|s| s.monitor.clone())
            .collect()
    }
}

/// The windows of a program's desktop, shared by its screens.
pub struct Desk {
    program: &'static str,
    desktop: Box<dyn Desktop>,
    /// Where the commands a device asks for go: the program's own
    /// ([`crate::order`]), as the application's would.
    order: fn(&str),
    state: Mutex<State>,
    signal: Condvar,
    works: AtomicBool,
    /// The desktop lists its windows once the user logs in again.
    after_login: AtomicBool,
}

impl fmt::Debug for Desk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Desk")
            .field("works", &self.works())
            .finish_non_exhaustive()
    }
}

impl Desk {
    /// A desk over `desktop`, asked once now: the thread that looks after
    /// it is started by [`Desk::start`].
    pub fn new(program: &'static str, desktop: Box<dyn Desktop>) -> Arc<Self> {
        let desk = Arc::new(Self {
            program,
            desktop,
            order: crate::order,
            state: Mutex::default(),
            signal: Condvar::new(),
            works: AtomicBool::new(false),
            after_login: AtomicBool::new(false),
        });
        desk.try_desktop(&mut desk.lock(), Instant::now());
        desk
    }

    /// A desk over `desktop`, looked after by a thread of its own.
    pub fn start(program: &'static str, desktop: Box<dyn Desktop>) -> Arc<Self> {
        let desk = Self::new(program, desktop);
        let looked = Arc::clone(&desk);
        let started = thread::Builder::new()
            .name("windows".into())
            .spawn(move || loop {
                looked.look(Instant::now());
                let state = looked.lock();
                let wait = state
                    .remember
                    .next_due(Instant::now())
                    .map_or(LOOK_EVERY, |d| d.min(LOOK_EVERY));
                let _ = looked.signal.wait_timeout(state, wait);
            });
        if let Err(e) = started {
            say!(program, "the window list did not start: {e}");
            desk.works.store(false, Ordering::Relaxed);
        }
        desk
    }

    /// Whether the desktop lists its windows: devices that connect now are
    /// offered the list (`caps::WINDOWS`).
    pub fn works(&self) -> bool {
        self.works.load(Ordering::Relaxed)
    }

    /// Notes whether the desktop lists its windows once the user logs in
    /// again, as GNOME does with Vitral's extension enabled and not loaded
    /// yet: devices that connect while it does not list them are told so
    /// (`caps::more::WINDOWS_AFTER_LOGIN`).
    pub fn set_after_login(&self, after_login: bool) {
        self.after_login.store(after_login, Ordering::Relaxed);
    }

    /// Whether the desktop does not list its windows now and will once the
    /// user logs in again ([`Desk::set_after_login`]).
    pub fn after_login(&self) -> bool {
        !self.works() && self.after_login.load(Ordering::Relaxed)
    }

    /// The list as the devices have it; asking keeps it looked after.
    pub fn published(&self, now: Instant) -> Arc<Published> {
        let mut state = self.lock();
        state.wanted_until = Some(now + WANTED_FOR);
        Arc::clone(&state.published)
    }

    /// Wakes `watcher` whenever the list changes, while it lives.
    pub fn watch(&self, watcher: &Arc<dyn Fn() + Send + Sync>) {
        let mut state = self.lock();
        state.watchers.retain(|w| w.strong_count() > 0);
        state.watchers.push(Arc::downgrade(watcher));
    }

    /// The program, for messages.
    pub fn program(&self) -> &'static str {
        self.program
    }

    /// Scale, fractional-scale, and primary-display capabilities of this desktop.
    pub fn offers(&self) -> (bool, bool, bool) {
        let d = &self.desktop;
        (d.can_scale(), d.fractional_scale(), d.can_make_primary())
    }

    /// Gives the program `command`, as a device asked ([`crate::command`]).
    pub fn order(&self, command: &str) {
        (self.order)(command);
    }

    /// The same desk, its commands going to `order`: for tests.
    #[cfg(test)]
    pub(super) fn ordering(self: Arc<Self>, order: fn(&str)) -> Arc<Self> {
        let mut desk = Arc::into_inner(self).expect("a desk not shared yet");
        desk.order = order;
        Arc::new(desk)
    }

    /// Notes the scale chosen for `device`'s own screen, in percent, or the
    /// sender's choice (`None`): devices are told.
    pub fn chose_scale(&self, device: &str, scale: Option<u32>) {
        self.chose(device, |c| c.scale = scale);
    }

    /// Notes whether `device`'s own screen is the main display.
    pub fn chose_primary(&self, device: &str, primary: bool) {
        self.chose(device, |c| c.primary = primary);
    }

    fn chose(&self, device: &str, change: impl FnOnce(&mut Chosen)) {
        let mut state = self.lock();
        change(state.chosen.entry(device.to_owned()).or_default());
        state.asked = true;
        drop(state);
        self.signal.notify_all();
    }

    /// Notes that `device`, called `name`, shows `monitor` now, extending
    /// the desktop onto it or mirroring it.
    pub fn showing(
        &self,
        device: &str,
        name: &str,
        (monitor, extends): (Option<&str>, bool),
        now: Instant,
    ) {
        let mut state = self.lock();
        match monitor {
            Some(monitor) => {
                let showing = Showing {
                    name: name.to_owned(),
                    monitor: monitor.to_owned(),
                    extends,
                    said: now,
                };
                state.showing.insert(device.to_owned(), showing);
            }
            None => {
                state.showing.remove(device);
            }
        }
    }

    /// A device asked for the list: it is looked at, and sent, now.
    pub fn ask(&self) {
        self.lock().asked = true;
        self.signal.notify_all();
    }

    /// A device asked for window `id` to go to `monitor`: done by the
    /// thread, if `id` is still listed.
    pub fn bring(&self, id: u32, monitor: &str) {
        let mut state = self.lock();
        if state.moves.len() >= MOST_MOVES {
            eprintln!(
                "{}: a window move was dropped: too many asked at once",
                self.program
            );
            return;
        }
        state.moves.push((id, monitor.to_owned()));
        drop(state);
        self.signal.notify_all();
    }

    /// Remembers live windows on `monitor` before a timed-out or rescaled screen changes.
    pub fn remember_monitor(&self, device: &str, place: usize, monitor: Option<&str>) {
        if !self.works() {
            return;
        }
        let windows = remember::fetch_windows(&*self.desktop, monitor);
        let rem = &mut self.lock().remember;
        remember::record_live(
            self.program,
            rem,
            device,
            place,
            monitor,
            windows.as_deref(),
        );
    }

    /// Schedules moving remembered windows of `(device, place)` back onto `monitor`.
    pub fn restore_when_ready(&self, device: &str, place: usize, monitor: Monitored) {
        self.restore_after(device, place, monitor, Duration::ZERO);
    }

    /// Like [`Self::restore_when_ready`], waiting `delay` before moving windows
    /// back so a live monitor reconfiguration (such as scaling) settles first.
    pub fn restore_after(&self, device: &str, place: usize, monitor: Monitored, delay: Duration) {
        let mut state = self.lock();
        if state
            .remember
            .schedule_after(device, place, monitor, Instant::now(), delay)
        {
            state.asked = true;
            drop(state);
            self.signal.notify_all();
        }
    }

    /// Clears remembered windows for `device` (on explicit off/unplug/forget/mirror).
    pub fn forget_device(&self, device: &str) {
        self.lock().remember.forget(device);
    }

    /// One turn of the thread at `now`: the moves asked, pending reconnect
    /// restorations, then a look at the desktop where the list is wanted, and
    /// the screens woken if it changed.
    pub fn look(&self, now: Instant) {
        let mut state = self.lock();
        if !self.works() {
            if state.tried.is_some_and(|at| now < at + TRY_AGAIN) {
                return;
            }
            self.try_desktop(&mut state, now);
            if !self.works() {
                return;
            }
        }
        let moves = std::mem::take(&mut state.moves);
        if !moves.is_empty() {
            // The desktop is asked without the lock: a screen may ask meanwhile.
            let keyed: Vec<_> = moves
                .into_iter()
                .map(|(id, monitor)| (id, state.ids.key(id), monitor))
                .collect();
            drop(state);
            for (id, key, monitor) in keyed {
                self.move_window(id, key, &monitor);
            }
            state = self.lock();
            state.asked = true;
        }
        let ready = state.remember.take_ready(now);
        if !ready.is_empty() {
            let owned = state.owned_monitors();
            drop(state);
            let done = remember::run_all(&*self.desktop, &ready, &owned);
            state = self.lock();
            if remember::finish_all(self.program, &mut state.remember, done) {
                state.asked = true;
            }
        }
        let wanted = state.wanted_until.is_some_and(|until| now < until);
        if !wanted && !state.asked {
            return;
        }
        drop(state);
        let (monitors, windows) = (self.desktop.monitors(), self.desktop.windows());
        let focus = self.desktop.text_focus();
        let mut state = self.lock();
        let (monitors, windows) = match (monitors, windows) {
            (Ok(m), Ok(w)) => (m, w),
            (Err(e), _) | (_, Err(e)) => return self.failed(&mut state, now, &*e),
        };
        if self.publish(&mut state, now, (monitors, windows), focus) {
            let watchers: Vec<_> = state.watchers.iter().filter_map(Weak::upgrade).collect();
            drop(state);
            for wake in watchers {
                wake();
            }
        }
    }

    /// Compares what the desktop says now with what the devices have, and
    /// replaces it where it changed; true if it did.
    fn publish(
        &self,
        state: &mut State,
        now: Instant,
        (monitors, windows): (Vec<Monitor>, Vec<Window>),
        focus: Option<String>,
    ) -> bool {
        let keys: Vec<u64> = windows.iter().map(|w| w.key).collect();
        let ids = state.ids.assign(&keys);
        let seen: Listing = (monitors, ids.into_iter().zip(windows).collect());
        let old = Arc::clone(&state.published);
        let sent = (old.monitors.clone(), old.windows.clone());
        let first = old.monitors.is_empty() && old.windows.is_empty();
        let listing = if std::mem::take(&mut state.asked) || first {
            state.settle.clear();
            Some(seen)
        } else {
            state.settle.look(now, seen, &sent)
        };
        let (monitors, windows) = listing.unwrap_or(sent);
        state.showing.retain(|_, s| now < s.said + SHOWN_FOR);
        let mut showing: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for s in state.showing.values() {
            showing
                .entry(s.monitor.clone())
                .or_default()
                .push(s.name.clone());
        }
        for names in showing.values_mut() {
            names.sort();
            names.dedup();
        }
        let owned = state.showing.values().filter(|s| s.extends);
        let owned = owned.map(|s| s.monitor.clone()).collect();
        // A text field that lost the keyboard is said once a second look
        // finds none either: focus moving from one field to the next does
        // not close a device's keyboard.
        let unfocused = std::mem::replace(&mut state.unfocused, focus.is_none());
        let focus = match focus {
            None if !unfocused => old.focus.clone(),
            focus => focus,
        };
        let new = Published {
            monitors,
            windows,
            showing,
            owned,
            focus,
            chosen: state.chosen.clone(),
        };
        if new == *old {
            return false;
        }
        state.published = Arc::new(new);
        true
    }

    /// Moves window `id`, of `key` on the desktop if still listed, to
    /// `monitor`; says in the log what was not done.
    fn move_window(&self, id: u32, key: Option<u64>, monitor: &str) {
        let program = self.program;
        let Some(key) = key else {
            say!(
                program,
                "a device asked to move window {id}, which is not listed: ignored"
            );
            return;
        };
        match self.desktop.bring(key, monitor) {
            Ok(()) => say!(program, "window {id} went to {monitor}, as a device asked"),
            Err(e) => say!(program, "window {id} did not go to {monitor}: {e}"),
        }
    }

    /// Asks the desktop for its windows, to know whether it lists them;
    /// says so in the log when that changes.
    fn try_desktop(&self, state: &mut State, now: Instant) {
        match self.desktop.windows() {
            Ok(_) => {
                if !self.works() {
                    eprintln!("{}: {}", self.program, log_lines::WINDOWS_LISTED);
                }
                state.tried = Some(now);
                self.works.store(true, Ordering::Relaxed);
            }
            Err(e) => self.failed(state, now, &*e),
        }
    }

    /// The desktop did not list its windows: said once, then asked again
    /// every [`TRY_AGAIN`]; devices that connect meanwhile are not offered
    /// the list.
    fn failed(&self, state: &mut State, now: Instant, e: &(dyn std::error::Error + Send + Sync)) {
        if state.tried.is_none() || self.works() {
            eprintln!("{}: {}: {e}", self.program, log_lines::WINDOWS_UNLISTED);
        }
        state.tried = Some(now);
        self.works.store(false, Ordering::Relaxed);
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}
