// SPDX-License-Identifier: AGPL-3.0-only
//! Windows Graphics Capture (`windows-capture`): GPU-composed monitor frames
//! with Windows 11 dirty-region cropping, zero-idle readback pause, and
//! adaptive capture pacing driven by connected receiver display rates.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use vitral_proto::Rect;
use vitral_sender::screen::pixels::{self, update_area_bgra, update_bgra};
use vitral_sender::screen::Latest;
use vitral_sender::Result;
use windows_capture::capture::{Context, GraphicsCaptureApiHandler};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::{GraphicsCaptureApi, InternalCaptureControl};
use windows_capture::monitor::Monitor;
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};

use super::flash::Flash;
use super::flush::{Flush, Paced};
use super::log::{ensure_borderless, report_border, report_regions, tell_missed, tell_near_top};
use super::pace::Arrival;
use super::regions::{self, Read, Region};
use super::watch::{watch, End};
use super::{find, window_list, Shown, RETRY};
use crate::place::{self, Place};

const GONE_AFTER: Duration = Duration::from_secs(10);
const GONE_RETRY: Duration = Duration::from_secs(1);
const OPENS_WITHIN: Duration = Duration::from_secs(5);
const WHOLE_EVERY: Duration = Duration::from_secs(2);
/// How long the pictures are read whole after a read found a change the
/// system did not say: a taskbar's preview opens with an animation the
/// system's changed areas leave out, and it came to a device in one piece,
/// up to 2 s late, at the next whole read.
const WHOLE_AFTER_MISS: Duration = Duration::from_secs(1);

type Error = Box<dyn std::error::Error + Send + Sync>;

/// Takes in each picture the system hands over, with where the windows
/// are.
struct Handler {
    latest: Arc<Latest>,
    /// The monitor as it was when sharing started: where it is now, and
    /// what the windows are listed against, is `place.now(&shown)`.
    shown: Shown,
    /// Where the monitor is now, and its name.
    place: Arc<Place>,
    /// Set when the system ends the capture.
    ended: Arc<AtomicBool>,
    /// Black flashes held back and the newest picture awaiting [`Flash::wait`].
    flash: Arc<Mutex<(Flash, Option<Held>)>>,
    /// The system says which areas of each picture changed.
    dirty: bool,
    /// Size and timestamp of the last full-frame read.
    whole: Option<((u32, u32), Instant)>,
    /// Area read from dirty rects and reported regions for full-frame checks.
    said: Option<(Option<Rect>, Vec<Region>)>,
    /// Last log times for near-top regions and missed dirty changes.
    told: (Option<Instant>, Option<Instant>),
    /// Capture pacing, and the read a skipped picture arms.
    flush: Arc<Flush>,
}

/// A black picture held back until the display settles.
struct Held {
    number: u64,
    size: (u32, u32),
    stride: usize,
    bytes: Vec<u8>,
}

impl GraphicsCaptureApiHandler for Handler {
    type Flags = (Arc<Latest>, Shown, Arc<Place>, Arc<AtomicBool>, bool);
    type Error = Error;

    fn new(context: Context<Self::Flags>) -> std::result::Result<Self, Error> {
        let (latest, shown, place, ended, dirty) = context.flags;
        let flush = Flush::start(shown.clone(), Arc::clone(&place), Arc::clone(&latest));
        Ok(Self {
            latest,
            shown,
            place,
            ended,
            flash: Arc::default(),
            dirty,
            whole: None,
            said: None,
            told: (None, None),
            flush,
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame<'_>,
        control: InternalCaptureControl,
    ) -> std::result::Result<(), Error> {
        if self.latest.is_closed() {
            control.stop();
            return Ok(());
        }
        let arrived = Instant::now();
        // Held while the picture is read: the armed read waits for it.
        let flush = Arc::clone(&self.flush);
        let Some(mut paced) = flush.lock() else {
            return Ok(());
        };
        if paced.before_read(arrived) {
            self.whole = None;
            return Ok(());
        }
        if self.latest.showing() == 0 {
            self.whole = None;
            paced.forget();
            return Ok(());
        }
        let size = (frame.width(), frame.height());
        if paced.pace.arrived(arrived, self.latest.capture_interval()) == Arrival::Skip {
            self.skip_dirty(&mut paced, frame, size);
            flush.wake();
            return Ok(());
        }
        paced.unknown = false;
        match self.changed_area(&mut paced, frame, size, arrived) {
            Some(None) => return Ok(()),
            Some(Some(area)) => {
                let (right, bottom) = (area.x + area.w, area.y + area.h);
                let mut buffer = frame.buffer_crop(area.x, area.y, right, bottom)?;
                let stride = buffer.row_pitch() as usize;
                let raw = buffer.as_raw_buffer();
                window_list::tell(&self.latest, &self.place.now(&self.shown));
                self.latest.record_with(size, arrived, |screen, rows| {
                    update_area_bgra(raw, (area, stride), size.0 as usize, screen, rows)
                });
                return Ok(());
            }
            None => {}
        }
        let mut buffer = frame.buffer()?;
        let (width, height) = (buffer.width(), buffer.height());
        let stride = buffer.row_pitch() as usize;
        let raw = buffer.as_raw_buffer();
        // A black picture after one that was not, or a first blank one, is a
        // flash: held back, and recorded only if no picture follows it.
        let blank = pixels::blank(raw, width as usize, height as usize, stride);
        {
            let Ok(mut flash) = self.flash.lock() else {
                return Ok(());
            };
            let (number, now) = flash.0.arrived(blank);
            if !now {
                // The next picture is read whole: the areas the system
                // says changed are from this one, not recorded.
                self.whole = None;
                flash.1 = Some(Held {
                    number,
                    size: (width, height),
                    stride,
                    bytes: raw.to_vec(),
                });
                let (wait, started) = (flash.0.wait(), flash.0.started());
                drop(flash);
                if started {
                    self.settle_later(number, wait);
                }
                return Ok(());
            }
            flash.1 = None;
        }
        paced.painted = true;
        self.whole = Some(((width, height), arrived));
        let said = self.said.take();
        let missed = record(
            &self.latest,
            &self.place.now(&self.shown),
            ((width, height), stride),
            raw,
            arrived,
            said.as_ref().map(|(area, _)| *area),
        );
        if let (Some(missed), Some((_, regions))) = (missed, said) {
            paced.missed = Some(arrived);
            tell_missed(&mut self.told.1, missed, &regions, arrived);
        }
        Ok(())
    }

    fn on_closed(&mut self) -> std::result::Result<(), Error> {
        say!("the system ended the screen capture");
        self.ended.store(true, Ordering::SeqCst);
        Ok(())
    }
}

impl Drop for Handler {
    fn drop(&mut self) {
        self.flush.close();
    }
}

impl Handler {
    /// Records dirty metadata of a paced/skipped frame without touching the
    /// GPU buffer, for the next picture read or the read it arms.
    fn skip_dirty(&mut self, paced: &mut Paced, frame: &Frame<'_>, size: (u32, u32)) {
        let valid = self.dirty && self.whole.is_some_and(|(known, _)| known == size);
        let ok = valid
            && frame.dirty_regions().ok().is_some_and(|raw| {
                let r: Vec<Region> = raw.iter().map(|d| (d.x, d.y, d.width, d.height)).collect();
                paced.pending.fold(&r, size)
            });
        paced.size = size;
        if !ok {
            self.whole = None;
            paced.pending.clear();
            paced.unknown = true;
        } else if !paced.unknown && paced.pending.area().is_none() {
            // Nothing changed in the pictures skipped.
            paced.pace.disarm();
        }
    }

    fn changed_area(
        &mut self,
        paced: &mut Paced,
        frame: &Frame<'_>,
        size: (u32, u32),
        now: Instant,
    ) -> Option<Option<Rect>> {
        self.said = None;
        let (known, read_at) = self.whole.filter(|_| self.dirty)?;
        if known != size || self.latest.list_changed() {
            paced.pending.clear();
            return None;
        }
        let regions: Vec<Region> = frame
            .dirty_regions()
            .ok()?
            .iter()
            .map(|r| (r.x, r.y, r.width, r.height))
            .collect();
        let read = paced.pending.merge(regions::to_read(&regions, size), size);
        tell_near_top(&mut self.told.0, &regions, size, read, now);
        let unsaid = paced
            .missed
            .is_some_and(|at| now.saturating_duration_since(at) < WHOLE_AFTER_MISS);
        let due = unsaid || now.saturating_duration_since(read_at) >= WHOLE_EVERY;
        match read {
            Read::Nothing if !due => paced.nothing_changed(),
            Read::Area(area) if !due => Some(Some(area)),
            _ => {
                let area = regions::bounds(&regions, size).map(|b| regions::aligned(b, size));
                self.said = Some((area, regions));
                None
            }
        }
    }

    /// Records held picture `number` after `wait` if no picture came
    /// since: the screen really turned black.
    fn settle_later(&self, number: u64, wait: Duration) {
        let (flash, latest, shown) = (
            Arc::clone(&self.flash),
            Arc::clone(&self.latest),
            self.place.now(&self.shown),
        );
        let _ = thread::Builder::new()
            .name("black picture".into())
            .spawn(move || {
                thread::sleep(wait);
                let Ok(mut flash) = flash.lock() else {
                    return;
                };
                if !flash.0.settled(number) {
                    return;
                }
                if let Some(held) = flash.1.take().filter(|h| h.number == number) {
                    let at = Instant::now();
                    let picture = (held.size, held.stride);
                    record(&latest, &shown, picture, &held.bytes, at, None);
                }
            });
    }
}

/// Takes in a picture of `size`, rows `stride` bytes apart, with where the
/// windows are. For a picture whose changes the system said, `said` is the
/// area read for them (if any): returns where the picture changed outside
/// it ([`regions::find_missed`]).
fn record(
    latest: &Latest,
    shown: &Shown,
    ((width, height), stride): ((u32, u32), usize),
    raw: &[u8],
    arrived: Instant,
    said: Option<Option<Rect>>,
) -> Option<Rect> {
    window_list::tell(latest, shown);
    let mut missed = None;
    latest.record_with((width, height), arrived, |screen, rows| {
        let changed = update_bgra(raw, (width as usize, 0, stride), screen, rows);
        if let (Some(said), Some(Some(_))) = (said, changed) {
            missed = regions::find_missed(rows, said);
        }
        changed
    });
    missed
}

/// Starts WGC capture of `shown` into `latest` and restarts on mode changes.
pub(super) fn start(shown: &Shown, place: &Arc<Place>, latest: &Arc<Latest>) -> Result<()> {
    let ended = Arc::new(AtomicBool::new(false));
    // A monitor just attached or resized may briefly fail GraphicsCaptureItem creation.
    let since = Instant::now();
    let first = loop {
        match open(shown, place, latest, &ended) {
            Ok(control) => break control,
            Err(_) if since.elapsed() < OPENS_WITHIN => thread::sleep(RETRY),
            Err(e) => return Err(e),
        }
    };
    let (shown, place, latest) = (shown.clone(), Arc::clone(place), Arc::clone(latest));
    thread::Builder::new()
        .name("capture".into())
        .spawn(move || keep(first, &shown, &place, &latest, &ended))?;
    Ok(())
}

/// Keeps the capture of `shown` going: opens it again when the system ends
/// it, and when the monitor moves. Windows Graphics Capture keeps handing
/// over pictures of a monitor that moved on the desktop (another monitor
/// removed or resized beside it), but only of the part it says changed, over
/// a picture left black: the devices kept a black band. The capture opened
/// again hands over the whole monitor, which is read whole while it settles.
fn keep(
    mut control: Control,
    shown: &Shown,
    place: &Arc<Place>,
    latest: &Arc<Latest>,
    ended: &Arc<AtomicBool>,
) {
    loop {
        let at = place.area();
        let end = watch(
            || latest.is_closed(),
            || ended.load(Ordering::SeqCst) || control.is_finished(),
            || place.area(),
            at,
        );
        if end == End::Closed {
            let _ = control.stop();
            return;
        }
        if end == End::Moved {
            say!("capture: the monitor moved; the screen capture starts again");
            let _ = control.stop();
        }
        let (since, mut told, mut gone) = (Instant::now(), false, false);
        let mut first = end == End::Moved;
        control = loop {
            if !std::mem::take(&mut first) {
                thread::sleep(RETRY);
            }
            if latest.is_closed() {
                return;
            }
            ended.store(false, Ordering::SeqCst);
            match open(shown, place, latest, ended) {
                Ok(control) => {
                    say!("the screen capture started again");
                    latest.settle();
                    break control;
                }
                Err(e) => {
                    if !told {
                        say!("the screen capture cannot start again yet ({e})");
                        told = true;
                    }
                    if !gone && since.elapsed() > GONE_AFTER && located(shown, place).is_none() {
                        say!("the monitor shown is gone; waiting for it to come back");
                        gone = true;
                    }
                    if gone {
                        thread::sleep(GONE_RETRY);
                    }
                }
            }
        };
    }
}

type Control = windows_capture::capture::CaptureControl<Handler, Error>;

/// The name of `shown` now, via `place`.
fn located(shown: &Shown, place: &Place) -> Option<String> {
    let monitors: Vec<Shown> = super::monitors()
        .ok()?
        .into_iter()
        .map(|(_, m)| m)
        .collect();
    let now = place.now(shown);
    place::located(&monitors, &now.name, place.area()).map(|m| m.name.clone())
}

/// Opens monitor `shown` without cursor or border when supported.
fn open(
    shown: &Shown,
    place: &Arc<Place>,
    latest: &Arc<Latest>,
    ended: &Arc<AtomicBool>,
) -> Result<Control> {
    ensure_borderless();
    let monitors = Monitor::enumerate().map_err(|e| e.to_string())?;
    let named = |name: &str| {
        monitors
            .iter()
            .find(|m| m.device_name().is_ok_and(|n| n == name))
            .copied()
    };
    let monitor = located(shown, place)
        .as_deref()
        .and_then(named)
        .or_else(|| named(&shown.name))
        .or_else(|| {
            find(shown)
                .and_then(|m| m.name().ok())
                .as_deref()
                .and_then(named)
        })
        .ok_or("the monitor is gone")?;
    // Prefer Windows 11 dirty regions; fall back to full-frame capture.
    let dirty = GraphicsCaptureApi::is_dirty_region_supported().unwrap_or(false);
    let modes: &[DirtyRegionSettings] = if dirty {
        &[
            DirtyRegionSettings::ReportOnly,
            DirtyRegionSettings::Default,
        ]
    } else {
        &[DirtyRegionSettings::Default]
    };
    let mut last = String::new();
    for &regions in modes {
        let dirty = regions == DirtyRegionSettings::ReportOnly;
        let mut border_err = None;
        for border in [
            DrawBorderSettings::WithoutBorder,
            DrawBorderSettings::Default,
        ] {
            let settings = Settings::new(
                monitor,
                CursorCaptureSettings::WithoutCursor,
                border,
                SecondaryWindowSettings::Default,
                MinimumUpdateIntervalSettings::Default,
                regions,
                ColorFormat::Bgra8,
                (
                    Arc::clone(latest),
                    shown.clone(),
                    Arc::clone(place),
                    Arc::clone(ended),
                    dirty,
                ),
            );
            match Handler::start_free_threaded(settings) {
                Ok(control) => {
                    report_regions(dirty);
                    report_border(
                        border == DrawBorderSettings::WithoutBorder,
                        border_err.as_deref(),
                    );
                    return Ok(control);
                }
                Err(e) => {
                    last = e.to_string();
                    if border == DrawBorderSettings::WithoutBorder {
                        border_err = Some(last.clone());
                    }
                }
            }
        }
    }
    Err(last.into())
}
