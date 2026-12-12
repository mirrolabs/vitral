// SPDX-License-Identifier: AGPL-3.0-only
//! The visible top-level windows of the desktop, in the order the system
//! enumerates them, which is their stacking order, the topmost first: the
//! sender copies a window that moved instead of sending its pixels again,
//! and leaves out of the copy what the windows above it cover.
//!
//! One `EnumWindows` collects the handles; each visible one is then read
//! with a few calls that take only the handle and memory of this program.
//! Its frame is read once (`DWMWA_EXTENDED_FRAME_BOUNDS`, the frame without
//! the shadow, in physical pixels), so its corners come from the same
//! moment even while it is dragged.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, TRUE};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect,
    IsIconic, IsWindowVisible, WindowFromPoint, GA_ROOT, GWL_EXSTYLE, WS_EX_LAYERED,
    WS_EX_TRANSPARENT,
};

use crate::top_window::TopWindow;

/// Margin around a monitor's bounds when pre-filtering via `GetWindowRect` so
/// invisible DWM shadow borders never falsely reject a window near the edge.
const FRAME_MARGIN: i32 = 32;
/// How long cached `DwmGetWindowAttribute` results stay valid while a window's
/// `GetWindowRect` is unchanged. Moves/resizes bypass the cache immediately;
/// virtual-desktop cloaking changes refresh within this bound.
const DWM_CACHE_TTL: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CachedDwm {
    rough: (i32, i32, i32, i32),
    checked: Instant,
    /// `None` if the window was cloaked or failed `DWMWA_EXTENDED_FRAME_BOUNDS`.
    frame: Option<(i32, i32, i32, i32)>,
}

#[derive(Default)]
struct DwmCache {
    entries: HashMap<u64, CachedDwm>,
}

impl DwmCache {
    fn lookup(
        &self,
        id: u64,
        rough: (i32, i32, i32, i32),
        now: Instant,
    ) -> Option<Option<(i32, i32, i32, i32)>> {
        let entry = self.entries.get(&id)?;
        if entry.rough == rough && now.saturating_duration_since(entry.checked) < DWM_CACHE_TTL {
            Some(entry.frame)
        } else {
            None
        }
    }

    fn store(
        &mut self,
        id: u64,
        rough: (i32, i32, i32, i32),
        now: Instant,
        frame: Option<(i32, i32, i32, i32)>,
    ) {
        self.entries.insert(
            id,
            CachedDwm {
                rough,
                checked: now,
                frame,
            },
        );
    }

    fn prune(&mut self, live_ids: &[u64], now: Instant) {
        self.entries.retain(|id, entry| {
            now.saturating_duration_since(entry.checked) < DWM_CACHE_TTL && live_ids.contains(id)
        });
    }
}

fn dwm_cache() -> &'static Mutex<DwmCache> {
    static CACHE: OnceLock<Mutex<DwmCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(DwmCache::default()))
}

/// The visible top-level windows, the topmost first; empty if the system
/// does not list them.
pub fn list() -> Vec<TopWindow> {
    let mut handles: Vec<HWND> = Vec::new();
    let list = LPARAM(&mut handles as *mut Vec<HWND> as isize);
    // SAFETY: `found` is called on this thread, before EnumWindows returns,
    // with `list`, the address of `handles`, which lives past the call and
    // is not otherwise used meanwhile.
    if unsafe { EnumWindows(Some(found), list) }.is_err() {
        return Vec::new();
    }
    handles.into_iter().filter_map(describe).collect()
}

/// Active visible top-level windows intersecting `bounds` (`left, top, right,
/// bottom` in virtual desktop pixels), topmost first. Filters out invisible,
/// minimized, click-through overlay, and off-monitor windows via cheap win32k
/// calls before making any `DwmGetWindowAttribute` IPC calls to `dwm.exe`.
pub fn list_on(bounds: (i32, i32, i32, i32)) -> Vec<TopWindow> {
    let mut handles: Vec<HWND> = Vec::new();
    let list = LPARAM(&mut handles as *mut Vec<HWND> as isize);
    // SAFETY: `found` is called on this thread, before EnumWindows returns,
    // with `list`, the address of `handles`, which lives past the call and
    // is not otherwise used meanwhile.
    if unsafe { EnumWindows(Some(found), list) }.is_err() {
        return Vec::new();
    }
    for window in unlisted_on(bounds) {
        put_first(&mut handles, Some(window));
    }
    let now = Instant::now();
    let live_ids: Vec<u64> = handles.iter().map(|h| h.0 as usize as u64).collect();
    let windows = handles
        .into_iter()
        .filter_map(|w| describe_on(w, bounds, now))
        .collect();
    if let Ok(mut cache) = dwm_cache().lock() {
        cache.prune(&live_ids, now);
    }
    windows
}

/// The windows the user sees on `bounds` that `EnumWindows` may leave out:
/// the foreground window, and the top-level window under each of nine
/// points spread over `bounds`, as the pointer would find it.
fn unlisted_on(bounds: (i32, i32, i32, i32)) -> Vec<HWND> {
    let (l, t, r, b) = bounds;
    let mut found = Vec::new();
    // SAFETY: takes no arguments and touches no memory of this program.
    let foreground = unsafe { GetForegroundWindow() };
    found.push(foreground);
    for (x, y) in sample_points(l, t, r, b) {
        // SAFETY: takes a point by value and touches no memory of this program.
        let under = unsafe { WindowFromPoint(POINT { x, y }) };
        if under.is_invalid() {
            continue;
        }
        // SAFETY: the handle is only a value the system checks.
        found.push(unsafe { GetAncestor(under, GA_ROOT) });
    }
    found.retain(|w| !w.is_invalid());
    found.dedup();
    found
}

/// Nine points spread over the rectangle from (`l`, `t`) to (`r`, `b`): at
/// a sixth, a half and five sixths of each side.
fn sample_points(l: i32, t: i32, r: i32, b: i32) -> Vec<(i32, i32)> {
    let at = |from: i32, to: i32, sixths: i64| {
        (i64::from(from) + (i64::from(to) - i64::from(from)) * sixths / 6) as i32
    };
    let mut points = Vec::with_capacity(9);
    for y in [1, 3, 5] {
        for x in [1, 3, 5] {
            points.push((at(l, r, x), at(t, b, y)));
        }
    }
    points
}

/// Puts `window` first in `handles`, the topmost, if it is not there.
///
/// Windows 11's Start menu, its search and their flyouts draw in a band
/// above the other windows, which `EnumWindows` leaves out
/// ([`unlisted_on`] finds them). Open from a device, the Start menu covered
/// its display and was the foreground window, but was not listed: its
/// opening fell to the desktop below, which never plays, and went exactly,
/// step by step.
fn put_first<T: PartialEq>(handles: &mut Vec<T>, window: Option<T>) {
    if let Some(window) = window.filter(|w| !handles.contains(w)) {
        handles.insert(0, window);
    }
}

/// Notes one window handle in the list `list` points to, and goes on.
extern "system" fn found(window: HWND, list: LPARAM) -> BOOL {
    // SAFETY: `list` is the address of the Vec that `list()` lent to
    // EnumWindows, alive and borrowed by nothing else during the call.
    let handles = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
    handles.push(window);
    TRUE
}

fn overlaps_bounds(rect: (i32, i32, i32, i32), bounds: (i32, i32, i32, i32)) -> bool {
    let (l, t, r, b) = rect;
    let (bl, bt, br, bb) = bounds;
    l < r
        && t < b
        && r > bl.saturating_sub(FRAME_MARGIN)
        && b > bt.saturating_sub(FRAME_MARGIN)
        && l < br.saturating_add(FRAME_MARGIN)
        && t < bb.saturating_add(FRAME_MARGIN)
}

/// Describes `window` only if it is visible, non-minimized, non-overlay,
/// roughly intersects `bounds`, and is not cloaked by DWM. Reuses cached
/// `DwmGetWindowAttribute` results while `(hwnd, GetWindowRect)` is unchanged
/// within [`DWM_CACHE_TTL`], cutting steady-state `dwm.exe` IPC overhead to ~0,
/// but for the shell's surfaces shown by uncloaking them, the Start menu's
/// among them ([`crate::top_window::uncloaks`]), which keep their rectangle
/// while closed: a handful of windows, read with each picture.
fn describe_on(window: HWND, bounds: (i32, i32, i32, i32), now: Instant) -> Option<TopWindow> {
    // SAFETY: the handle is only a value the system checks.
    if !unsafe { IsWindowVisible(window) }.as_bool() {
        return None;
    }
    // SAFETY: the handle is only a value the system checks.
    if unsafe { IsIconic(window) }.as_bool() {
        return None;
    }
    // SAFETY: the handle is only a value the system checks; a window gone gives 0.
    let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32;
    let overlay = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
    if style & overlay == overlay {
        return None;
    }
    let mut rough = RECT::default();
    // SAFETY: `rough` is a valid local `RECT` written by `GetWindowRect`.
    if unsafe { GetWindowRect(window, &mut rough) }.is_err() {
        return None;
    }
    let rough_rect = (rough.left, rough.top, rough.right, rough.bottom);
    if !overlaps_bounds(rough_rect, bounds) {
        return None;
    }
    let id = window.0 as usize as u64;
    let class = class(window);
    // A surface shown by uncloaking it is read afresh: it shows in place.
    let remembered = !crate::top_window::uncloaks(&class);
    let cached = dwm_cache()
        .lock()
        .ok()
        .filter(|_| remembered)
        .and_then(|cache| cache.lookup(id, rough_rect, now));
    let frame = match cached {
        Some(frame) => frame?,
        None => {
            let fresh = query_dwm_frame(window);
            match dwm_cache().lock() {
                Ok(mut cache) if remembered => cache.store(id, rough_rect, now, fresh),
                _ => {}
            }
            fresh?
        }
    };
    Some(TopWindow {
        id,
        frame,
        minimized: false,
        cloaked: false,
        click_through: false,
        shell: crate::top_window::is_shell(&class),
        class,
    })
}

/// The window class of `window`; empty if it cannot be read.
fn class(window: HWND) -> String {
    let mut class = [0u16; 64];
    // SAFETY: `class` is a local buffer whose length the call is given with
    // it; the handle is only a value the system checks, a window gone gives 0.
    let len = unsafe { GetClassNameW(window, &mut class) };
    let len = usize::try_from(len).unwrap_or(0).min(class.len());
    String::from_utf16_lossy(&class[..len])
}

fn query_dwm_frame(window: HWND) -> Option<(i32, i32, i32, i32)> {
    let mut cloaked = 0u32;
    // SAFETY: `cloaked` is a valid local `u32` of the given size.
    let cloaked_read = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        )
    };
    if cloaked_read.is_ok() && cloaked != 0 {
        return None;
    }
    let mut frame = RECT::default();
    // SAFETY: `frame` is a valid local `RECT` of the given size.
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut frame as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        )
    }
    .ok()?;
    Some((frame.left, frame.top, frame.right, frame.bottom))
}

/// What the system says of `window`, if it is visible and its frame can be
/// read; a window closed since it was listed gives nothing.
fn describe(window: HWND) -> Option<TopWindow> {
    // SAFETY: the handle is only a value the system checks; a window gone
    // since it was listed gives false.
    if !unsafe { IsWindowVisible(window) }.as_bool() {
        return None;
    }
    let mut frame = RECT::default();
    // SAFETY: `frame` is a RECT of this frame, of the size given, which is
    // what this attribute writes; the handle is a value the system checks.
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut frame as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        )
    }
    .ok()?;
    let mut cloaked = 0u32;
    // SAFETY: `cloaked` is a u32 of this frame, of the size given, which is
    // what this attribute writes; the handle is a value the system checks.
    let cloaked_read = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        )
    };
    // SAFETY: the handle is only a value the system checks.
    let minimized = unsafe { IsIconic(window) }.as_bool();
    // SAFETY: the handle is only a value the system checks; a window gone
    // gives 0, no style.
    let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32;
    let overlay = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
    let class = class(window);
    Some(TopWindow {
        id: window.0 as usize as u64,
        frame: (frame.left, frame.top, frame.right, frame.bottom),
        minimized,
        cloaked: cloaked_read.is_ok() && cloaked != 0,
        click_through: style & overlay == overlay,
        shell: crate::top_window::is_shell(&class),
        class,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nine_points_spread_over_a_display() {
        // A phone's display right of three monitors.
        let points = sample_points(5760, 47, 8100, 1127);
        assert_eq!(points.len(), 9);
        assert_eq!(points[0], (6150, 227));
        assert_eq!(points[4], (6930, 587));
        assert_eq!(points[8], (7710, 947));
        assert!(points
            .iter()
            .all(|&(x, y)| (5760..8100).contains(&x) && (47..1127).contains(&y)));
    }

    #[test]
    fn the_foreground_window_left_out_is_put_first() {
        // The Start menu, in a band above the windows: not enumerated.
        let mut handles = vec![7, 3, 9];
        put_first(&mut handles, Some(42));
        assert_eq!(handles, [42, 7, 3, 9]);
        // An application's window in the foreground is listed already.
        put_first(&mut handles, Some(3));
        assert_eq!(handles, [42, 7, 3, 9]);
        put_first(&mut handles, None);
        assert_eq!(handles.len(), 4);
    }

    #[test]
    fn bounds_prefilter_rejects_other_monitors_and_keeps_margin_edges() {
        let monitor = (1920, 0, 4480, 1600);
        // Window squarely on the primary monitor (0..1920): skipped before DWM IPC.
        assert!(!overlaps_bounds((0, 0, 1800, 1080), monitor));
        // Window right along the shared border within shadow margin: kept for DWM check.
        assert!(overlaps_bounds((1000, 0, 1900, 1080), monitor));
        // Window inside the target monitor: kept.
        assert!(overlaps_bounds((2000, 100, 3200, 900), monitor));
        // Empty rect: rejected.
        assert!(!overlaps_bounds((2000, 100, 2000, 900), monitor));
    }

    #[test]
    fn dwm_cache_hits_while_rect_is_unchanged_and_invalidates_on_move_or_expiry() {
        let mut cache = DwmCache::default();
        let t0 = Instant::now();
        let rough = (100, 100, 900, 700);
        let frame = (107, 100, 893, 693);
        cache.store(42, rough, t0, Some(frame));
        cache.store(99, rough, t0, None);

        // Same rect within TTL: cache hit (including negative hit for cloaked window).
        assert_eq!(
            cache.lookup(42, rough, t0 + Duration::from_millis(200)),
            Some(Some(frame))
        );
        assert_eq!(
            cache.lookup(99, rough, t0 + Duration::from_millis(200)),
            Some(None)
        );
        // Moved by 1 px: immediate cache miss.
        assert_eq!(
            cache.lookup(42, (101, 100, 901, 700), t0 + Duration::from_millis(10)),
            None
        );
        // Past TTL: expired miss.
        assert_eq!(cache.lookup(42, rough, t0 + DWM_CACHE_TTL), None);

        // Closed handle is pruned immediately; still-live handle stays while fresh.
        cache.prune(&[42], t0 + Duration::from_millis(100));
        assert!(cache.entries.contains_key(&42));
        assert!(!cache.entries.contains_key(&99));
    }
}
