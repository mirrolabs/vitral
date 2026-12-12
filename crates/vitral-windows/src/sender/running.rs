// SPDX-License-Identifier: AGPL-3.0-only
//! The screens a sender serves: one per monitor shown, each recorded and
//! served to its receivers in threads of its own.

use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use vitral_sender::screen::{self, Latest, Screen, Serving};
use vitral_sender::{ConnectedReceiver, Result};

use super::Args;
use crate::capture::{self, Shown};
use crate::cursor;
use crate::extend;
use crate::input::Injector;
use crate::place::{self, Place};

/// One monitor's screen: how to hand it receivers, its pictures, where it
/// is, its mode, and its thread.
pub(super) struct Running {
    pub(super) arrivals: mpsc::Sender<ConnectedReceiver>,
    pub(super) latest: Arc<Latest>,
    pub(super) place: Arc<Place>,
    pub(super) shown: Shown,
    pub(super) mode: (u32, u32),
    pub(super) thread: JoinHandle<Result<()>>,
    /// When it was last handed a receiver.
    handed: Instant,
    /// Since when no receiver has been connected to this screen.
    idle_since: Option<Instant>,
    /// The name of the device it was last handed while extending the
    /// desktop: what its scale follows ([`extend::rescale`]); and what its
    /// mode follows ([`Suited`]).
    shown_on: Option<String>,
    suited: Option<Suited>,
}

/// What a virtual monitor's mode follows ([`extend::suit`]): its device, by
/// fingerprint, the size of that device's screen, and how many pictures a
/// second it shows, where it said.
struct Suited {
    device: String,
    size: (u32, u32),
    rate: Option<u32>,
}

/// How long a receiver handed to a screen may take to show there.
const SHOWS_WITHIN: Duration = Duration::from_secs(3);
/// How long a virtual monitor given a new mode may take before its
/// pictures have that size: the first picture a device gets is then of its
/// own size, not of the old one, resampled, until the next.
const NEW_MODE_WITHIN: Duration = Duration::from_secs(3);

impl Running {
    /// Hands `receiver` to this screen, giving a virtual monitor the mode of
    /// the device's screen, if it said one, at the rate chosen for it
    /// ([`crate::refresh`]), and waiting for a picture of that size. The
    /// log says how long after its greeting, and how long the mode and the
    /// scale took: what a device whose first picture is late waited for.
    pub(super) fn take(
        &mut self,
        mut receiver: ConnectedReceiver,
        size: Option<(u32, u32)>,
        extended: bool,
    ) {
        let (handed, started) = (receiver.since_greeted(), Instant::now());
        receiver.extends = extended;
        if let (true, Some(size)) = (extended, size) {
            self.suited = Some(Suited {
                device: receiver.device.clone(),
                size,
                rate: receiver.display_rate,
            });
            self.suit();
        }
        let mode = started.elapsed();
        if extended {
            self.shown_on = Some(receiver.name.clone());
            self.rescale(None);
        }
        eprintln!(
            "link: {}: handed to {} {} ms after its greeting; its mode took {} ms, \
             its scale {} ms",
            receiver.name,
            self.shown.model,
            handed.as_millis(),
            mode.as_millis(),
            started.elapsed().saturating_sub(mode).as_millis()
        );
        let _ = self.arrivals.send(receiver);
        // Its first picture may predate Windows' drawing of the monitor, or
        // changes the capture dropped while no device was shown the screen.
        self.latest.settle();
        self.handed = Instant::now();
        self.idle_since = None;
        self.latest.wake();
    }

    /// Gives the virtual monitor the mode of its device's screen, at the
    /// rate chosen for the device, as the application chose it now or
    /// before; once the mode changed, waits until the pictures have it.
    pub(super) fn suit(&mut self) {
        let Some(suited) = &self.suited else {
            return;
        };
        let smooth = crate::refresh::chosen(&suited.device);
        let hz = crate::refresh::wanted(smooth, suited.rate);
        let before = self.mode;
        let name = self.place.name();
        self.mode = extend::suit(&name, &self.shown.model, before, suited.size, hz);
        if self.mode != before {
            self.wait_for_mode();
            self.latest.settle();
        }
    }

    /// Waits up to [`NEW_MODE_WITHIN`] for a picture of the monitor's new
    /// mode, and says how long it took.
    fn wait_for_mode(&self) {
        let (started, model) = (Instant::now(), &self.shown.model);
        let (width, height) = self.mode;
        while started.elapsed() < NEW_MODE_WITHIN {
            if self.latest.size() == Some(self.mode) {
                say!(
                    "{model} showed {width}x{height} {} ms after its mode changed",
                    started.elapsed().as_millis()
                );
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        say!(
            "{model} showed no picture of {width}x{height} within {} ms \
             of its mode changing; its device gets the old size until one comes",
            NEW_MODE_WITHIN.as_millis()
        );
    }

    /// Gives the virtual monitor the scale chosen for it ([`extend::rescale`]):
    /// `choice` when the application chose one now.
    pub(super) fn rescale(&mut self, choice: Option<Option<u32>>) {
        if let Some(device) = &self.shown_on {
            extend::rescale(&self.place.name(), &self.shown.model, device, choice);
            self.latest.settle();
        }
    }

    /// True if this screen shows no receiver, nor was handed one of late:
    /// its device left.
    pub(super) fn unused(&self) -> bool {
        self.latest.showing() == 0 && self.handed.elapsed() > SHOWS_WITHIN
    }

    /// Updates idle tracking from current receiver count and returns how long
    /// this screen has been continuously unused, if at all.
    pub(super) fn idle_for(&mut self, now: Instant) -> Option<Duration> {
        if self.latest.showing() > 0 || self.handed.elapsed() <= SHOWS_WITHIN {
            self.idle_since = None;
            return None;
        }
        let since = *self.idle_since.get_or_insert(now);
        Some(now.saturating_duration_since(since))
    }

    /// Stops serving and capturing this screen, waits for its sender loop to
    /// finish, and optionally removes its virtual display slot from Windows.
    pub(super) fn close(self, remove_virtual: bool) {
        let model = self.shown.model.clone();
        self.latest.close();
        drop(self.arrivals);
        let _ = self.thread.join();
        if remove_virtual && extend::remove_model(&model) {
            say!("removed virtual display {model}");
        }
    }
}

/// Starts capturing `shown`, following where it is, and serving it to the
/// receivers handed to it, in threads of their own.
pub(super) fn start_screen(
    shown: &Shown,
    args: &Args,
    serving: Serving,
    latest_list: &LatestList,
    gone: &mpsc::Sender<()>,
) -> Result<Running> {
    let latest = Arc::new(Latest::default());
    latest.set_steady(serving.video.steady);
    if let Ok(mut all) = latest_list.lock() {
        all.push(Arc::clone(&latest));
    }
    let place = place::follow(shown, Arc::clone(&latest))?;
    capture::start(
        shown.clone(),
        &place,
        Arc::clone(&latest),
        args.capture,
        args.fps,
    )?;
    cursor::start(Arc::clone(&place), Arc::clone(&latest))?;
    let screen = Screen {
        input: Injector::start(Arc::clone(&place))?,
        latest: Arc::clone(&latest),
        windows: crate::bring::here(&place),
    };
    let (arrivals, arrived) = mpsc::channel();
    let gone = gone.clone();
    let thread = thread::Builder::new()
        .name("screen".into())
        .spawn(move || screen::serve(screen, arrived, gone, serving))?;
    Ok(Running {
        arrivals,
        latest,
        place,
        shown: shown.clone(),
        mode: (shown.width, shown.height),
        thread,
        handed: Instant::now(),
        idle_since: None,
        shown_on: None,
        suited: None,
    })
}

/// The pictures of every screen, which the main loop wakes when a link has
/// news. Not to be confused with `vitral-display`'s `Wakers`, which also waits.
pub(super) type LatestList = Arc<Mutex<Vec<Arc<Latest>>>>;
