// SPDX-License-Identifier: AGPL-3.0-only
//! The screens a sender serves, each recorded and served to its receivers
//! in threads of its own, and what wakes them.

use std::collections::HashMap;
use std::sync::{mpsc, Arc, Condvar, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use vitral_sender::bring::{self, Desk, Here, Monitored};
use vitral_sender::gnome::{self, Session, Source};
use vitral_sender::screen::{self, Input, Latest, Screen, Serving};
use vitral_sender::split::Extra;
use vitral_sender::{ConnectedReceiver, Result};

use super::desktop::Desktop;
use super::monitors::report_placement;
use super::primary;
use super::{Args, PROGRAM};
use crate::capture::{self, Capture};
use crate::kde;
use crate::wlr;

/// Pairs a GNOME/PipeWire screen session with its PipeWire capture and fast
/// cursor handles so both stop cleanly BEFORE Mutter tears down the session.
struct GnomeScreen {
    cursor: Option<gnome::Cursor>,
    capture: Option<Capture>,
    session: Session,
}

impl Input for GnomeScreen {
    fn deliver(&self, msg: vitral_proto::Message) -> Result<()> {
        self.session.deliver(msg)
    }

    fn deliver_heard(&self, msg: vitral_proto::Message, heard: Instant) -> Result<()> {
        self.session.deliver_heard(msg, heard)
    }

    fn feed(&self) -> Option<vitral_sender::played::Feed> {
        Some(self.session.feed())
    }
}

impl Drop for GnomeScreen {
    fn drop(&mut self) {
        if let Some(mut cur) = self.cursor.take() {
            cur.stop();
        }
        if let Some(mut cap) = self.capture.take() {
            cap.stop();
        }
    }
}

/// Wakes whatever waits: the screens, for input and acknowledgements, and
/// the loop that hands out receivers, for a new one.
#[derive(Default)]
pub(super) struct Wakers {
    pub(super) screens: Mutex<Vec<Arc<Latest>>>,
    arrived: Mutex<bool>,
    signal: Condvar,
}

impl Wakers {
    pub(super) fn wake(&self) {
        if let Ok(screens) = self.screens.lock() {
            for latest in screens.iter() {
                latest.wake();
            }
        }
        if let Ok(mut arrived) = self.arrived.lock() {
            *arrived = true;
            self.signal.notify_all();
        }
    }

    pub(super) fn wait(&self, timeout: Duration) {
        let Ok(guard) = self.arrived.lock() else {
            return;
        };
        if let Ok((mut arrived, _)) = self.signal.wait_timeout_while(guard, timeout, |a| !*a) {
            *arrived = false;
        }
    }
}

/// A screen's thread, and how to hand it receivers.
pub(super) struct Running {
    pub(super) arrivals: mpsc::Sender<ConnectedReceiver>,
    pub(super) latest: Arc<Latest>,
    pub(super) thread: JoinHandle<Result<()>>,
    /// The monitor added on Sway or Hyprland, by its name there.
    pub(super) output: Option<String>,
    /// Resolves this screen's desktop monitor key once known.
    pub(super) monitor: Monitored,
    /// Since when no receiver has been connected to this screen.
    idle_since: Option<Instant>,
}

/// Grace window before an idle virtual display is removed after disconnect.
pub(super) const IDLE_REMOVE_AFTER: Duration = Duration::from_secs(15);

impl vitral_sender::reap::DeviceScreen for Running {
    fn idle_for(&mut self, now: Instant) -> Option<Duration> {
        Running::idle_for(self, now)
    }

    fn unused(&self) -> bool {
        self.latest.showing() == 0
    }
}

impl Running {
    /// Updates idle tracking and returns how long this screen has been unused.
    pub(super) fn idle_for(&mut self, now: Instant) -> Option<Duration> {
        if self.latest.showing() > 0 {
            self.idle_since = None;
            return None;
        }
        let since = *self.idle_since.get_or_insert(now);
        Some(now.saturating_duration_since(since))
    }

    /// Closes this screen and joins its serving thread, dropping its virtual
    /// display session cleanly.
    pub(super) fn close(self) {
        self.latest.close();
        drop(self.arrivals);
        let _ = self.thread.join();
    }

    /// This screen's desktop monitor key, once known.
    pub(super) fn monitor_name(&self) -> Option<String> {
        (self.monitor)()
    }
}

/// The screen of the monitor on `connector` (`None` for the primary) that
/// devices mirror: the one serving it, or one `start` starts.
pub(super) fn mirror_screen<'a>(
    mirrors: &'a mut HashMap<Option<String>, Running>,
    connector: Option<String>,
    default: &Option<String>,
    start: impl Fn(&Source, Option<(u32, u32)>, Option<u32>) -> Result<Running>,
) -> Result<&'a mut Running> {
    use std::collections::hash_map::Entry;
    let connector = match mirrors.contains_key(&connector) {
        true => connector,
        false => match start(&Source::Mirror(connector.clone()), None, None) {
            Ok(running) => {
                mirrors.insert(connector.clone(), running);
                connector
            }
            Err(e) if connector != *default => {
                let name = connector.unwrap_or_default();
                say!("{name} cannot be mirrored ({e}); the main monitor is");
                default.clone()
            }
            Err(e) => return Err(e),
        },
    };
    match mirrors.entry(connector) {
        Entry::Occupied(running) => Ok(running.into_mut()),
        Entry::Vacant(place) => {
            let source = Source::Mirror(place.key().clone());
            Ok(place.insert(start(&source, None, None)?))
        }
    }
}

/// The outcome of the first screen that ended.
/// When the program stops with its input, every screen is waiting to end:
/// each is waited for, so that the monitor it added is removed before the
/// program ends, not left behind by a screen that ended first.
pub(super) fn finish(screens: impl Iterator<Item = Running>) -> Result<()> {
    primary::give_back_any();
    let screens: Vec<Running> = screens.collect();
    if vitral_sender::stopping::stopping() {
        for running in screens {
            let _ = running.thread.join();
        }
        return Ok(());
    }
    for running in screens {
        if running.thread.is_finished() {
            return running.thread.join().map_err(|_| "a screen stopped")?;
        }
    }
    Ok(())
}

/// The desktop's windows, where devices may bring them to their screens:
/// Sway's and Hyprland's through their sockets, GNOME's through Vitral's
/// extension, KDE Plasma's through a KWin script; labwc and other wlroots
/// compositors list none.
pub(super) fn windows_desk(desktop: &Desktop) -> Option<Arc<Desk>> {
    let listing: Box<dyn bring::Desktop> = match desktop {
        Desktop::Wlr(compositor) => Box::new(wlr::listing::Listing::of(compositor)?),
        Desktop::Kde => match kde::windows::Listing::start() {
            Ok(listing) => Box::new(listing),
            Err(e) => {
                say!("KDE Plasma's windows are not listed: {e}");
                return None;
            }
        },
        Desktop::Gnome => Box::new(gnome::listing::Listing::new().ok()?),
    };
    let desk = Desk::start(PROGRAM, listing);
    // GNOME lists its windows through Vitral's extension, which it loads
    // at login: devices are told when that is what they wait for.
    if matches!(desktop, Desktop::Gnome) && !desk.works() {
        desk.set_after_login(crate::extension::after_login());
    }
    Some(desk)
}

/// The window list of a screen recording `monitor`.
fn here(desk: Option<&Arc<Desk>>, monitor: &Monitored) -> Option<Here> {
    desk.map(|desk| Here {
        desk: Arc::clone(desk),
        monitor: Arc::clone(monitor),
    })
}

/// Closes and removes every virtual monitor owned by `device`, giving the
/// primary display back first and clearing any remembered windows when `forget`
/// is true.
pub(super) fn remove_device(
    desktop: &Desktop,
    device: &str,
    added: &mut HashMap<String, Running>,
    extra: &mut Extra<Running>,
    desk: Option<&Desk>,
    forget: bool,
) -> bool {
    primary::give_back(desktop, device, desk);
    if forget {
        if let Some(desk) = desk {
            desk.forget_device(device);
        }
    }
    let mut removed = false;
    for screen in extra.remove_device(device) {
        screen.close();
        removed = true;
    }
    if let Some(main) = added.remove(device) {
        main.close();
        removed = true;
    }
    removed
}

/// Gives back primary immediately when a device disconnects, remembers live
/// windows on its virtual monitors, and removes those past [`IDLE_REMOVE_AFTER`].
pub(super) fn reap_idle(
    desktop: &Desktop,
    added: &mut HashMap<String, Running>,
    extra: &mut Extra<Running>,
    now: Instant,
    desk: Option<&Desk>,
) {
    vitral_sender::reap::reap_idle(
        PROGRAM,
        added,
        extra,
        now,
        IDLE_REMOVE_AFTER,
        |device| primary::give_back(desktop, device, desk),
        |device, added, extra| {
            if let Some(desk) = desk {
                if let Some(main) = added.get(device) {
                    desk.remember_monitor(device, 0, (main.monitor)().as_deref());
                }
                for (place, screen) in extra.of_with_place(device) {
                    desk.remember_monitor(device, place, (screen.monitor)().as_deref());
                }
            }
            remove_device(desktop, device, added, extra, desk, false);
        },
    );
}

/// Drops any screen whose capture session ended unexpectedly (e.g. Mutter
/// closed a virtual RemoteDesktop session), giving back primary cleanly so the
/// receiver reconnects and receives a fresh monitor automatically.
pub(super) fn reap_dead(
    desktop: &Desktop,
    mirrors: &mut HashMap<Option<String>, Running>,
    added: &mut HashMap<String, Running>,
    extra: &mut Extra<Running>,
    wakers: &Wakers,
    desk: Option<&Desk>,
) {
    if vitral_sender::stopping::stopping() {
        return;
    }
    let mut dead_devices: Vec<String> = added
        .iter()
        .filter(|(_, r)| r.latest.is_closed())
        .map(|(d, _)| d.clone())
        .collect();
    for (device, r) in extra.iter() {
        if r.latest.is_closed() && !dead_devices.iter().any(|d| d == device) {
            dead_devices.push(device.to_owned());
        }
    }
    for device in &dead_devices {
        say!("virtual monitor of device {device} ended; recreating on reconnect");
        remove_device(desktop, device, added, extra, desk, false);
    }
    let dead_mirrors: Vec<Option<String>> = mirrors
        .iter()
        .filter(|(_, r)| r.latest.is_closed())
        .map(|(k, _)| k.clone())
        .collect();
    for key in dead_mirrors {
        if let Some(screen) = mirrors.remove(&key) {
            say!("mirrored monitor session ended; recreating on reconnect");
            screen.close();
        }
    }
    if let Ok(mut screens) = wakers.screens.lock() {
        screens.retain(|l| !l.is_closed());
    }
}

/// Starts recording `source` on `desktop` and serving
/// it in a thread of its own; `desk` gives its devices the desktop's
/// windows.
#[allow(clippy::too_many_arguments)]
pub(super) fn start_screen(
    desktop: &Desktop,
    source: &Source,
    size: Option<(u32, u32)>,
    args: &Args,
    wakers: &Arc<Wakers>,
    gone: &mpsc::Sender<()>,
    serving: Serving,
    desk: Option<&Arc<Desk>>,
    saved_scale: Option<u32>,
) -> Result<Running> {
    let latest = Arc::new(Latest::default());
    if let Ok(mut screens) = wakers.screens.lock() {
        screens.push(Arc::clone(&latest));
    }
    if let Desktop::Wlr(compositor) = desktop {
        let session =
            wlr::Session::start(compositor, source, size, args.refresh, Arc::clone(&latest))?;
        let output = matches!(source, Source::Virtual).then(|| session.output().to_owned());
        if output.is_none() {
            say!("recording {} of {}", session.output(), compositor.name());
        }
        let recorded = session.output().to_owned();
        let monitor: Monitored = Arc::new(move || Some(recorded.clone()));
        let here = here(desk, &monitor);
        return serve(session, latest, gone, serving, here, monitor)
            .map(|running| Running { output, ..running });
    }
    if let Desktop::Kde = desktop {
        let session = kde::Session::start(source, size, args.refresh, Arc::clone(&latest))?;
        let output = matches!(source, Source::Virtual).then(|| session.output().to_owned());
        if output.is_none() {
            say!("recording {} of KDE Plasma", session.output());
        }
        let recorded = session.output().to_owned();
        let monitor: Monitored = Arc::new(move || Some(recorded.clone()));
        let here = here(desk, &monitor);
        return serve(session, latest, gone, serving, here, monitor)
            .map(|running| Running { output, ..running });
    }
    // The desktop before the new monitor, to report placement.
    let before = size.and_then(|_| gnome::desktop().ok());
    let session = Session::start(source)?;
    let windows = session.windows().ok();
    // A monitor added for a device is found in the display configuration,
    // where its windows are placed from.
    let connector = session.connector();
    // The monitor recorded, for the window list: the one mirrored, or the
    // one added, once found.
    let shown: Arc<OnceLock<String>> = match source {
        Source::Virtual => Arc::clone(&connector),
        Source::Mirror(connector) => {
            let primary = || gnome::monitors().ok()?.into_iter().find(|m| m.primary);
            let mirrored = connector.clone().or_else(|| primary().map(|m| m.id));
            Arc::new(mirrored.map(OnceLock::from).unwrap_or_default())
        }
    };
    let monitor: Monitored = Arc::new(move || shown.get().cloned());
    let here = here(desk, &monitor);
    // Seed a crisp fallback arrow whenever PipeWire will not deliver an initial
    // cursor bitmap (Hidden mode on GNOME < 48, or Mutter 48 virtual monitor init).
    let mut serving = serving;
    let cursor_mode = session.cursor_mode();
    if cursor_mode == gnome::CursorMode::Embedded {
        serving.sends_cursor = false;
    }
    if cursor_mode == gnome::CursorMode::Hidden
        || (cursor_mode == gnome::CursorMode::Metadata && matches!(source, Source::Virtual))
    {
        latest.set_cursor_image(capture::arrow());
    }
    let cursor = (cursor_mode != gnome::CursorMode::Embedded)
        .then(|| session.cursor(Arc::clone(&latest)).ok())
        .flatten();
    let capture_refresh = match source {
        Source::Virtual => gnome_virtual_max_fps(args.refresh),
        Source::Mirror(_) => args.refresh,
    };
    let capture = capture::start(
        session.node,
        size,
        capture_refresh,
        Arc::clone(&latest),
        windows,
        cursor.as_ref().map(gnome::Cursor::active),
    );
    if let Some(before) = before {
        let wake_desk = desk.cloned();
        thread::spawn(move || report_placement(&before, connector, wake_desk, saved_scale));
    }
    serve(
        GnomeScreen {
            cursor,
            capture: Some(capture),
            session,
        },
        latest,
        gone,
        serving,
        here,
        monitor,
    )
}

/// Serves the screen recorded into `latest`, its input going to `input`, in
/// a thread of its own.
fn serve<I: Input + 'static>(
    input: I,
    latest: Arc<Latest>,
    gone: &mpsc::Sender<()>,
    serving: Serving,
    windows: Option<Here>,
    monitor: Monitored,
) -> Result<Running> {
    let (arrivals, arrived) = mpsc::channel();
    let gone = gone.clone();
    let screen = Screen {
        input,
        latest: Arc::clone(&latest),
        windows,
    };
    let thread = thread::Builder::new()
        .name("screen".into())
        .spawn(move || screen::serve(screen, arrived, gone, serving))?;
    Ok(Running {
        arrivals,
        latest,
        thread,
        output: None,
        monitor,
        idle_since: None,
    })
}

/// PipeWire `maxFramerate` negotiated for a GNOME virtual monitor targeting
/// `refresh` Hz.
///
/// Mutter uses `maxFramerate` for both the virtual CRTC refresh rate and its
/// `min_interval_us = 1s / maxFramerate` recording gate. When both equal
/// `refresh`, sub-millisecond timer jitter trips `elapsed < min_interval_us`
/// and drops ~40% of frames at full rate (e.g. 60 fps throttled to ~36 fps).
/// Requesting `2 * refresh` (capped at 240 Hz) gives the gate headroom for
/// full-rate capture while Mutter stays damage-driven at zero idle cost and
/// the video encoder keeps `refresh` for accurate bitrate budgeting.
fn gnome_virtual_max_fps(refresh: u32) -> u32 {
    refresh.max(1).saturating_mul(2).min(240)
}

#[cfg(test)]
mod tests {
    use super::gnome_virtual_max_fps;

    #[test]
    fn gnome_virtual_max_fps_gives_mutter_gate_headroom_within_240_hz() {
        assert_eq!(gnome_virtual_max_fps(1), 2);
        assert_eq!(gnome_virtual_max_fps(30), 60);
        assert_eq!(gnome_virtual_max_fps(60), 120);
        assert_eq!(gnome_virtual_max_fps(90), 180);
        assert_eq!(gnome_virtual_max_fps(120), 240);
        assert_eq!(gnome_virtual_max_fps(240), 240);
    }
}
