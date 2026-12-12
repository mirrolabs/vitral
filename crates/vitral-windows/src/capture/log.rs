// SPDX-License-Identifier: AGPL-3.0-only
//! What the system's capture says in the log, and how often.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use vitral_proto::Rect;
use vitral_win32::capture_access::{request_borderless, BorderlessAccess};

use super::regions::{self, Read, Region};

/// The least time between two lines of the same kind.
const TELL_EVERY: Duration = Duration::from_secs(2);

/// Whether the log may say something again, last said at `told`: it is
/// then noted as said at `now`.
pub fn due(told: &mut Option<Instant>, now: Instant) -> bool {
    if told.is_some_and(|t| now.saturating_duration_since(t) < TELL_EVERY) {
        return false;
    }
    *told = Some(now);
    true
}

/// Says in the log, at most every two seconds, the areas the system said
/// changed when they reach the top of the screen, and what is read for them.
pub fn tell_near_top(
    told: &mut Option<Instant>,
    regions: &[Region],
    size: (u32, u32),
    read: Read,
    now: Instant,
) {
    if !regions::near_top(regions, size) || !due(told, now) {
        return;
    }
    let read = match read {
        Read::Nothing => "nothing".to_owned(),
        Read::Area(r) => format!("{},{} ({}x{})", r.x, r.y, r.w, r.h),
        Read::Whole => "the whole picture".to_owned(),
    };
    say!(
        "capture: the system says changed near the top: {}; read: {read}",
        regions::said(regions)
    );
}

/// Says in the log, at most every two seconds, that a picture read whole
/// found a change at `missed` that the system did not say.
pub fn tell_missed(told: &mut Option<Instant>, missed: Rect, regions: &[Region], now: Instant) {
    if !due(told, now) {
        return;
    }
    say!(
        "capture: a whole picture found a change at {},{} ({}x{}) the system did not say (it said: {})",
        missed.x,
        missed.y,
        missed.w,
        missed.h,
        regions::said(regions)
    );
}

/// Requests Windows 11 permission to hide the yellow capture border, once.
pub fn ensure_borderless() {
    static ACCESS: OnceLock<BorderlessAccess> = OnceLock::new();
    ACCESS.get_or_init(|| {
        let access = request_borderless();
        match access {
            BorderlessAccess::Allowed => {
                say!("capture: Windows granted borderless screen capture");
            }
            BorderlessAccess::Denied(reason) => {
                say!(
                    "capture: Windows denied borderless screen capture ({reason}); \
                     enable Screenshot borders in Settings -> Privacy & security"
                );
            }
            BorderlessAccess::Unavailable => {}
        }
        access
    });
}

/// Says once if capture had to fall back to Windows's yellow border.
pub fn report_border(without_border: bool, err: Option<&str>) {
    static TOLD: AtomicBool = AtomicBool::new(false);
    if without_border || TOLD.swap(true, Ordering::SeqCst) {
        return;
    }
    match err {
        Some(e) if !e.is_empty() => {
            say!("capture: falling back to the system border ({e})");
        }
        _ => say!("capture: falling back to the system border"),
    }
}

/// Says once how the pictures are read: only where they changed, or whole.
pub fn report_regions(dirty: bool) {
    static TOLD: AtomicBool = AtomicBool::new(false);
    if TOLD.swap(true, Ordering::SeqCst) {
        return;
    }
    let msg = if dirty {
        "the system says which areas changed: only those are read"
    } else {
        "each picture is read whole: this Windows version reports no dirty regions"
    };
    say!("{msg}");
}
