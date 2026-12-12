// SPDX-License-Identifier: AGPL-3.0-only
//! The read armed by a skipped picture ([`super::pace`]): a thread of its
//! own sleeps until a skip arms it, and then until it is due; if no picture
//! came by then, it reads what the skipped pictures changed through the
//! system's screen read (`xcap`), the area only when the system said it.
//!
//! The same thread reads the whole monitor while its picture settles
//! ([`super::settle`]), and once it stopped changing ([`super::audit`]).
//!
//! The capture's handler holds the same lock while it reads a picture, so a
//! picture and the reads of this thread are never recorded out of order.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use vitral_proto::Rect;
use vitral_sender::screen::pixels::{self, update_area};
use vitral_sender::screen::Latest;

use super::audit::Audit;
use super::pace::Pace;
use super::regions::PendingDirty;
use super::settle::Settle;
use super::{find, window_list, Shown};
use crate::place::Place;

/// What the capture's handler and the armed read share.
#[derive(Default)]
pub struct Paced {
    pub pace: Pace,
    /// What the pictures skipped changed, as the system said.
    pub pending: PendingDirty,
    /// A picture was skipped whose changes the system did not say: the
    /// armed read reads the whole screen.
    pub unknown: bool,
    /// The size of the pictures skipped.
    pub size: (u32, u32),
    /// The reads of the whole monitor while its picture settles.
    settle: Settle,
    /// The reads of the whole monitor once its picture stopped changing.
    audit: Audit,
    /// When the last read of the whole monitor that could hold newer pixels
    /// than a picture ended: any read while the picture settles, and a read
    /// of the still monitor that found a change.
    read_at: Option<Instant>,
    /// When the log last said that a read of the still monitor found a
    /// change.
    told: Option<Instant>,
    /// The capture ended: the thread ends.
    closed: bool,
    /// A picture of the desktop was recorded: until then, a blank read of a
    /// monitor just made is never recorded ([`super::first_picture`]).
    pub painted: bool,
    /// When a read of the whole monitor last found a change the system had
    /// not said: its pictures are read whole for a while
    /// ([`super::graphics`]).
    pub missed: Option<Instant>,
}

impl Paced {
    /// True if a picture that `arrived` then is to be dropped: it came
    /// before the last read of the whole monitor ended, so it may be older
    /// than what was read, and the areas it says changed would go over the
    /// read's newer pixels. The capture's handler reads the next picture
    /// whole. The screen was not still, so the monitor is read again
    /// ([`Settle::disturbed`], [`Audit::due`]); where no read follows, the
    /// picture is kept, as nothing else would bring what it changed.
    pub fn before_read(&mut self, arrived: Instant) -> bool {
        self.read_at.is_some_and(|read| arrived <= read)
            && (self.settle.disturbed(Instant::now()) || self.audit.due().is_some())
    }

    /// Nothing changed in the picture that arrived, and nothing of it is
    /// read: it takes no turn in the capture's pacing ([`Pace::unread`]).
    /// Returns what the capture's handler reads of it: no area.
    pub fn nothing_changed(&mut self) -> Option<Option<Rect>> {
        self.pace.unread();
        Some(None)
    }

    /// Nothing skipped is to be read any more.
    pub fn forget(&mut self) {
        self.pace.disarm();
        self.pending.clear();
        self.unknown = false;
    }
}

/// How often the thread looks for a request to read the monitor again
/// ([`vitral_sender::screen::Latest::settle`]) while nothing is due, should
/// the wake of a request be lost: a request wakes the thread
/// ([`Flush::start`]), so that a window's animation is read from its first
/// picture, not up to this long after.
const POLL: Duration = Duration::from_millis(100);

/// The armed read of one capture.
#[derive(Default)]
pub struct Flush {
    paced: Mutex<Paced>,
    armed: Condvar,
}

impl Flush {
    /// Starts the thread that reads the screen `shown`, wherever `place`
    /// says it is, into `latest` when a skip armed it.
    pub fn start(shown: Shown, place: Arc<Place>, latest: Arc<Latest>) -> Arc<Self> {
        let flush = Arc::new(Self::default());
        // A request to read the monitor again wakes the thread. The wake
        // takes no lock: the thread that asks may hold the picture, which
        // this thread's reads wait for.
        let asked = Arc::downgrade(&flush);
        latest.on_settle(move || {
            if let Some(flush) = asked.upgrade() {
                flush.wake();
            }
        });
        let owned = Arc::clone(&flush);
        let spawned = thread::Builder::new()
            .name("skipped picture".into())
            .spawn(move || owned.run(&shown, &place, &latest));
        if let Err(e) = spawned {
            say!("capture: a skipped last picture cannot be read later ({e})");
        }
        flush
    }

    /// The state shared with the thread, `None` if a holder panicked.
    pub fn lock(&self) -> Option<MutexGuard<'_, Paced>> {
        self.paced.lock().ok()
    }

    /// Wakes the thread: a skip armed a read, or the capture ended.
    pub fn wake(&self) {
        self.armed.notify_one();
    }

    /// Ends the thread.
    pub fn close(&self) {
        if let Some(mut paced) = self.lock() {
            paced.closed = true;
        }
        self.wake();
    }

    fn run(&self, shown: &Shown, place: &Place, latest: &Latest) {
        let Some(mut paced) = self.lock() else {
            return;
        };
        loop {
            if paced.closed || latest.is_closed() {
                return;
            }
            let now = Instant::now();
            paced.settle.asked(latest.settles(), now);
            paced.settle.asked_later(latest.settles_later(), now);
            if latest.showing() == 0 {
                paced.audit.rest();
            } else {
                paced.audit.recorded(latest.pictures(), now);
            }
            if paced.settle.is_due(now) {
                settle(&mut paced, &place.now(shown), latest, now);
            } else if paced.settle.due().is_none() && paced.audit.is_due(now) {
                audit(&mut paced, &place.now(shown), latest, now);
            }
            // The reads while the picture settles are reads of the still
            // monitor too.
            if paced.settle.due().is_some() {
                paced.audit.put_off(now);
            }
            if paced.pace.take_due(now) {
                read(&mut paced, &place.now(shown), latest);
            }
            let now = Instant::now();
            let next = [paced.pace.flush_at(), paced.settle.due(), paced.audit.due()]
                .into_iter()
                .flatten()
                .min();
            let wait = next.map_or(POLL, |at| at.saturating_duration_since(now).min(POLL));
            // A request that came while this thread read woke nobody.
            if paced.settle.waits(latest.settles(), latest.settles_later()) {
                continue;
            }
            let Ok((guard, _)) = self.armed.wait_timeout(paced, wait) else {
                return;
            };
            paced = guard;
        }
    }
}

/// Reads the whole monitor `shown` into `latest` while its picture settles:
/// only what differs from the picture recorded goes to the devices.
fn settle(paced: &mut Paced, shown: &Shown, latest: &Latest, now: Instant) {
    let before = latest.pictures();
    if let Some(Ok(picture)) = find(shown).map(|m| m.capture_image()) {
        // A monitor just made is blank until the system draws it: its blank
        // reads wait, as long as it takes, behind the black picture recorded
        // for it ([`super::first_picture`]).
        if paced.painted || !super::is_blank_rgba(&picture) {
            paced.painted = true;
            window_list::tell(latest, shown);
            super::record(latest, &picture);
            // The read holds whatever the pictures skipped changed.
            paced.forget();
        }
    }
    paced.read_at = Some(Instant::now());
    let changed = latest.pictures() != before;
    if changed && !paced.settle.changed() {
        paced.missed = Some(now);
        say!("capture: a read of the whole monitor found a change the system had not handed over");
    }
    paced.settle.read(changed, now);
}

/// How often at most the log says that a read of the still monitor found a
/// change.
const TOLD_EVERY: Duration = Duration::from_secs(2);

/// Reads the whole monitor `shown` into `latest` once its picture stopped
/// changing ([`Audit`]): only what differs from the picture recorded goes
/// to the devices. A read that found nothing leaves the pictures that came
/// meanwhile as they are: the picture recorded was the screen's. It is
/// made only once no picture was recorded for [`super::audit::QUIET`], so
/// that it holds no picture of a screen that moves back.
fn audit(paced: &mut Paced, shown: &Shown, latest: &Latest, now: Instant) {
    if let Some(Ok(picture)) = find(shown).map(|m| m.capture_image()) {
        window_list::tell(latest, shown);
        super::record(latest, &picture);
        // The read holds whatever the pictures skipped changed.
        paced.forget();
    }
    let at = Instant::now();
    if !paced.audit.read(latest.pictures(), now) {
        return;
    }
    paced.read_at = Some(at);
    paced.missed = Some(at);
    let told = paced.told;
    if told.is_none_or(|told| at.saturating_duration_since(told) >= TOLD_EVERY) {
        paced.told = Some(at);
        say!("capture: a read of the still monitor found a change the system had not handed over");
    }
}

/// Reads on monitor `shown` what the pictures skipped changed, into
/// `latest`.
fn read(paced: &mut Paced, shown: &Shown, latest: &Latest) {
    let area = if paced.unknown {
        None
    } else {
        match paced.pending.area() {
            Some(area) => Some(area),
            None => return,
        }
    };
    let size = paced.size;
    paced.forget();
    let Some(monitor) = find(shown) else {
        return;
    };
    if (shown.width, shown.height) != size {
        return;
    }
    window_list::tell(latest, shown);
    match area {
        None => {
            if let Ok(picture) = monitor.capture_image() {
                super::record(latest, &picture);
            }
        }
        Some(area) => {
            let Ok(picture) = monitor.capture_region(area.x, area.y, area.w, area.h) else {
                return;
            };
            record_area(latest, size, area, picture.as_raw());
        }
    }
}

/// Records `raw`, RGBA pixels of `area`, on a screen of `size`.
fn record_area(latest: &Latest, size: (u32, u32), area: Rect, raw: &[u8]) {
    latest.record_with(size, Instant::now(), |screen, rows| {
        update_area(raw, (area, 0), size.0 as usize, screen, rows, pixels::rgba)
    });
}
