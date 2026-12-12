// SPDX-License-Identifier: AGPL-3.0-only
//! The monitor as last recorded: its picture, what changed since the sender
//! last looked, the cursor, and whether sustained motion plays.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use vitral_proto::Rect;

use super::moves::Seen;
use crate::motion::Motion;

mod cursor;
mod hand;
mod press;
mod settle;
mod steady;
mod windows;

pub(crate) use cursor::{FastCursor, FastCursorGuard};

/// What changed of the recorded monitor.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Changed {
    #[default]
    Nothing,
    Area(Rect),
    Everything,
}

impl Changed {
    /// Both changes together.
    pub fn and(self, other: Changed) -> Self {
        match (self, other) {
            (Changed::Everything, _) | (_, Changed::Everything) => Changed::Everything,
            (Changed::Nothing, c) | (c, Changed::Nothing) => c,
            (Changed::Area(a), Changed::Area(b)) => Changed::Area(a.union(b)),
        }
    }
}

/// What happened since the sender last asked.
#[derive(Default)]
pub struct News {
    pub changed: Changed,
    /// When the oldest of these changes was recorded.
    pub since: Option<Instant>,
    pub pointer: Option<Pointer>,
    /// A new cursor picture delivered apart from pointer coordinates.
    pub cursor_image: Option<CursorImage>,
}

/// A cursor picture, ARGB8888 with straight alpha, `density` pixels a side
/// for each of the monitor's: 1, or more for a picture finer than the
/// monitor, which shows sharp where a device enlarges it.
#[derive(Clone, PartialEq)]
pub struct CursorImage {
    pub width: u16,
    pub height: u16,
    pub hot_x: u16,
    pub hot_y: u16,
    pub pixels: Vec<u32>,
    pub density: u8,
}

/// Where the cursor is on the recorded monitor, and its latest picture; and
/// where the text cursor is (x, y, width, height), where the recorder knows.
#[derive(Clone, Default)]
pub struct Pointer {
    pub x: i32,
    pub y: i32,
    pub visible: bool,
    pub image: Option<CursorImage>,
    pub caret: Option<(i32, i32, u16, u16)>,
}

#[derive(Default)]
struct Slot {
    width: u32,
    height: u32,
    /// The monitor as last recorded, XRGB8888, row-major.
    screen: Vec<u32>,
    /// What changed since the sender last asked, and since when.
    changed: Changed,
    since: Option<Instant>,
    pointer: Option<Pointer>,
    cursor_image: Option<CursorImage>,
    last_visible: bool,
    /// Set to wake the sender for something else, such as input.
    woken: bool,
    /// For each row of the last picture, the first and last column that
    /// changed.
    rows: Vec<Option<(u32, u32)>>,
    /// Whether sustained motion plays on the monitor.
    motion: Option<Motion>,
    /// The tiles the recent pictures touched.
    touched: super::touched::Touched,
    /// Where the windows were seen, where the recorder knows them.
    windows: Seen,
    /// Devices this screen lets go of, to show another ([`Latest::let_go`]).
    let_go: Vec<String>,
    /// Whether what moves goes as video when found, as last said.
    pressed: Option<bool>,
    /// A video layer shows, which does not press a steady screen's motion
    /// ([`Latest::press`]).
    unpressed: bool,
    /// No receiver's video can carry what moves ([`Latest::set_video`]).
    no_video: bool,
    /// The screen is steady ([`Latest::set_steady`]).
    steady: bool,
    /// Where a finger last touched, until it moved [`SCROLL_FROM`] away.
    touched_at: Option<(i32, i32)>,
    /// Frames in a row whose window copies did not pay, and until when
    /// windows that move are no reason against video ([`Latest::frame_sent`]).
    unpaid: (u32, Option<Instant>),
    /// What a finger that moves does, as the frames it changes show.
    drag: hand::Drag,
}

/// How far, in pixels of the screen, a finger moves from where it touched
/// to scroll ([`Latest::input`]).
const SCROLL_FROM: u32 = 16;
/// Frames in a row whose window copies did not pay, and until when moving windows go as video.
const UNPAID_BYTES: u64 = 150 << 10;
const UNPAID_FRAMES: u32 = 2;
const UNPAID_FOR: Duration = Duration::from_millis(500);

/// Latest recorded picture, shared between the capture thread and sender.
#[derive(Default)]
pub struct Latest {
    slot: Mutex<Slot>,
    ready: Condvar,
    /// Pictures recorded with a change, since the start.
    pictures: AtomicU64,
    /// The receivers this screen shows now ([`Latest::showing`]).
    showing: AtomicUsize,
    /// Adaptive multi-screen capture pacing ([`super::load`]).
    load: super::load::ScreenLoad,
    /// Direct WebTransport cursor datagram sinks, outside `slot` so pointer
    /// moves never wait behind video encoding or frame reads.
    fast_cursors: Mutex<Vec<Arc<FastCursor>>>,
    next_fast_cursor: AtomicU64,
    /// Set when this screen's virtual monitor is being torn down.
    closed: AtomicBool,
    /// True while any connected receiver is visibly showing its video layer
    /// (lock-free hint for capture threads to throttle optional window queries).
    video_showing: AtomicBool,
    /// Requests to read the whole monitor again ([`Latest::settle`]), those
    /// to read it once the window list is still, what wakes the recorder for
    /// a request, and when the window list last changed ([`settle`]).
    settles: AtomicU64,
    settles_later: AtomicU64,
    settle_waker: Mutex<Option<settle::Waker>>,
    listed_anew: Mutex<Option<Instant>>,
}

impl Latest {
    /// How many pictures with a change were recorded since the start.
    pub fn pictures(&self) -> u64 {
        self.pictures.load(Ordering::Relaxed)
    }

    /// How many receivers this screen shows now.
    pub fn showing(&self) -> usize {
        self.showing.load(Ordering::Relaxed)
    }

    /// Says how many receivers this screen shows now.
    pub fn set_showing(&self, receivers: usize) {
        self.showing.store(receivers, Ordering::Relaxed);
        if receivers == 0 {
            self.video_showing.store(false, Ordering::Relaxed);
        }
        self.load.set_active(receivers > 0);
    }

    /// Updates active count and adaptive capture rate from receiver display rates.
    pub fn update_load(
        &self,
        receivers: usize,
        receiver_hz: Option<u32>,
        cap_fps: u32,
        has_cursor: bool,
    ) {
        self.showing.store(receivers, Ordering::Relaxed);
        if receivers == 0 {
            self.video_showing.store(false, Ordering::Relaxed);
        }
        let active = self.load.set_active(receivers > 0);
        self.load.set_target_fps(super::load::capture_fps(
            receiver_hz,
            cap_fps,
            active,
            has_cursor,
        ));
    }

    /// Lock-free hint: true while a connected receiver is actively displaying
    /// its video layer (updated by [`Self::press`]).
    pub fn video_showing(&self) -> bool {
        self.video_showing.load(Ordering::Relaxed)
    }

    /// Minimum interval between GPU capture readbacks for this screen.
    pub fn capture_interval(&self) -> Duration {
        self.load.capture_interval()
    }

    /// What happened since the last call, waiting at most `timeout` for a
    /// change, a cursor or [`Latest::wake`].
    pub fn take(&self, timeout: Duration) -> News {
        let Ok(guard) = self.slot.lock() else {
            return News::default();
        };
        let Ok((mut slot, _)) = self.ready.wait_timeout_while(guard, timeout, |s| {
            s.changed == Changed::Nothing
                && s.pointer.is_none()
                && s.cursor_image.is_none()
                && !s.woken
        }) else {
            return News::default();
        };
        slot.woken = false;
        News {
            changed: std::mem::take(&mut slot.changed),
            since: slot.since.take(),
            pointer: slot.pointer.take(),
            cursor_image: slot.cursor_image.take(),
        }
    }

    /// Ends the wait of [`Latest::take`]: the sender has something else to
    /// do, such as passing input on.
    pub fn wake(&self) {
        let mut slot = crate::lock(&self.slot);
        slot.woken = true;
        self.ready.notify_one();
    }

    /// Has this screen let go of `device`: its links close, and the device
    /// connects again by itself, to be shown another screen.
    pub fn let_go(&self, device: &str) {
        let mut slot = crate::lock(&self.slot);
        slot.let_go.push(device.to_owned());
        slot.woken = true;
        self.ready.notify_one();
    }

    /// The devices to let go of since the last call.
    pub fn to_let_go(&self) -> Vec<String> {
        self.slot
            .lock()
            .map(|mut slot| std::mem::take(&mut slot.let_go))
            .unwrap_or_default()
    }

    /// Copies `area` of the monitor, or all of it if `area` is `None` or
    /// does not fit, into `out`. Returns the monitor's size and the area
    /// copied; `None` before the first picture.
    pub fn read(&self, area: Option<Rect>, out: &mut Vec<u32>) -> Option<(u32, u32, Rect)> {
        let slot = self.slot.lock().ok()?;
        let (w, h) = (slot.width, slot.height);
        if slot.screen.is_empty() {
            return None;
        }
        let area = area
            .filter(|r| !r.is_empty() && r.fits_in(w, h))
            .unwrap_or(Rect::new(0, 0, w, h));
        super::pixels::copy_area(&slot.screen, w, area, out).then_some((w, h, area))
    }

    /// Copies `area` of the monitor into `out`, the parts of it past the
    /// monitor's right and bottom repeating its last column and row, as a
    /// video layer that covers the monitor takes them; false if there is no
    /// picture or `area` starts past it.
    pub fn read_padded(&self, area: Rect, out: &mut Vec<u32>) -> bool {
        let Ok(slot) = self.slot.lock() else {
            return false;
        };
        let (w, h) = (slot.width, slot.height);
        if slot.screen.is_empty() || area.is_empty() || area.x >= w || area.y >= h {
            return false;
        }
        super::pixels::copy_padded(&slot.screen, (w, h), area, out);
        true
    }

    /// Like [`Self::read_padded`], but updates only the active tiles of `mask`
    /// in place when `out` already holds the previous padded frame and fewer
    /// than 55 % of tiles are active.
    pub fn read_padded_masked(
        &self,
        area: Rect,
        mask: vitral_video::ActiveTiles<'_>,
        out: &mut Vec<u32>,
    ) -> bool {
        let Ok(slot) = self.slot.lock() else {
            return false;
        };
        let (w, h) = (slot.width, slot.height);
        if slot.screen.is_empty() || area.is_empty() || area.x >= w || area.y >= h {
            return false;
        }
        super::pixels::copy_padded_masked(&slot.screen, (w, h), area, mask, out);
        true
    }

    /// The size of the last picture, once there is one.
    pub fn size(&self) -> Option<(u32, u32)> {
        let slot = self.slot.lock().ok()?;
        (!slot.screen.is_empty()).then_some((slot.width, slot.height))
    }

    /// True if the latest picture changed a large part of the monitor just
    /// now, while no window moves ([`Motion::burst`]).
    pub fn burst(&self) -> bool {
        self.burst_at(Instant::now())
    }

    pub(crate) fn burst_at(&self, now: Instant) -> bool {
        let Ok(mut slot) = self.slot.lock() else {
            return false;
        };
        slot.motion.as_mut().is_some_and(|m| m.burst(now))
    }

    /// The tiles that pictures after `since` touched, and when the latest
    /// of them arrived (`super::touched`).
    pub fn tiles_since(
        &self,
        since: Option<Instant>,
        origin: (u32, u32),
    ) -> (Vec<(u32, u32)>, Option<Instant>) {
        let Ok(slot) = self.slot.lock() else {
            return (Vec::new(), since);
        };
        slot.touched.since(since, origin)
    }

    /// True if a picture after `since` is no longer among those
    /// [`Self::tiles_since`] tells of (`super::touched`).
    pub fn tiles_lost(&self, since: Option<Instant>) -> bool {
        self.slot.lock().is_ok_and(|slot| slot.touched.lost(since))
    }

    /// True while motion that started goes on ([`Motion::going_on`]).
    pub fn going_on(&self) -> bool {
        self.going_on_at(Instant::now())
    }

    pub(crate) fn going_on_at(&self, now: Instant) -> bool {
        let Ok(mut slot) = self.slot.lock() else {
            return false;
        };
        slot.motion.as_mut().is_some_and(|m| m.going_on(now))
    }

    /// True while sustained motion plays on the monitor.
    pub fn video_playing(&self) -> bool {
        self.video_playing_at(Instant::now())
    }

    pub(crate) fn video_playing_at(&self, now: Instant) -> bool {
        let Ok(mut slot) = self.slot.lock() else {
            return false;
        };
        slot.motion.as_mut().is_some_and(|m| m.playing(now))
    }

    /// True while exact copies are holding video back (a window moves or
    /// content scrolls).
    pub fn held_exact(&self) -> bool {
        self.held_exact_at(Instant::now())
    }

    pub(crate) fn held_exact_at(&self, now: Instant) -> bool {
        let Ok(slot) = self.slot.lock() else {
            return false;
        };
        slot.motion.as_ref().is_some_and(|m| m.held_exact(now))
    }

    /// Takes in a picture of `size` that arrived at `arrived`: `convert`
    /// brings the kept picture, row-major XRGB, up to date and returns the
    /// area that changed, if any (`None` for a picture it could not read),
    /// noting in its second argument, for each row, the first and last
    /// column that changed ([`super::pixels::update`] does both).
    pub fn record_with(
        &self,
        (w, h): (u32, u32),
        arrived: Instant,
        convert: impl FnOnce(&mut [u32], &mut Vec<Option<(u32, u32)>>) -> Option<Option<Rect>>,
    ) {
        if w == 0 || h == 0 {
            return;
        }
        let Ok(mut guard) = self.slot.lock() else {
            return;
        };
        let slot = &mut *guard;
        let resized = slot.width != w || slot.height != h;
        if resized {
            slot.screen.clear();
            slot.screen.resize(w as usize * h as usize, 0);
            (slot.width, slot.height) = (w, h);
            slot.motion = Some(slot.new_motion(w, h));
        }
        let rows = &mut slot.rows;
        let Some(area) = convert(&mut slot.screen, rows) else {
            return;
        };
        if area.is_some() {
            if let Some(motion) = &mut slot.motion {
                motion.picture(arrived, rows);
            }
            // A screen of a new size, its first picture among them, is no
            // motion: it goes exactly. Shown as video, the whole screen
            // showed the encoder's first, cold picture, black for a moment
            // on a phone that connected.
            if resized {
                slot.touched = Default::default();
            } else {
                slot.touched.picture(arrived, rows);
            }
        }
        let changed = match area {
            _ if resized => Changed::Everything,
            Some(area) => Changed::Area(area),
            None => return,
        };
        slot.changed = slot.changed.and(changed);
        slot.since.get_or_insert(arrived);
        self.pictures.fetch_add(1, Ordering::Relaxed);
        self.ready.notify_one();
    }

    /// Takes in where the cursor is, and its picture when it has a new one.
    pub fn point(&self, mut pointer: Pointer) {
        let active_fast = self.dispatch_fast_cursor(pointer.x, pointer.y, pointer.visible);
        let Ok(mut slot) = self.slot.lock() else {
            return;
        };
        let has_image = pointer.image.is_some();
        let has_caret = pointer.caret.is_some();
        let vis_changed = pointer.visible != slot.last_visible;
        slot.last_visible = pointer.visible;
        // Keep a cursor picture or caret the sender has not taken yet.
        let prev = slot.pointer.take();
        if pointer.image.is_none() {
            pointer.image = prev.as_ref().and_then(|p| p.image.clone());
        }
        if pointer.caret.is_none() {
            pointer.caret = prev.and_then(|p| p.caret);
        }
        slot.pointer = Some(pointer);
        let showing = self.showing.load(Ordering::Relaxed);
        let all_fast = showing > 0 && active_fast >= showing;
        if !all_fast || has_image || has_caret || vis_changed {
            self.ready.notify_one();
        }
    }
}
