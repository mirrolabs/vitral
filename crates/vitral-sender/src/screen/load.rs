// SPDX-License-Identifier: AGPL-3.0-only
//! Adaptive multi-screen load management and system CPU headroom.
//!
//! Keeps the host desktop (its compositor, audio, user apps) and every connected screen
//! responsive even with several active displays:
//! - Reserves CPU threads for the OS/compositor when configuring the global
//!   Rayon pool ([`reserve_system_headroom`]).
//! - Tracks how many screens currently have active receivers so background
//!   screens without the cursor pace down gracefully while the active screen
//!   retains full responsiveness ([`capture_fps`]).
//! - Caps each screen's capture cadence to its receiver's real refresh rate
//!   (e.g. 60 Hz for a 60 Hz TV even when `--fps 120` is set).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::time::Duration;

/// Number of screens in this process that currently have >= 1 connected receiver.
static ACTIVE_SCREENS: AtomicUsize = AtomicUsize::new(0);

/// Rayon worker thread budget that leaves half of the CPU cores free for the
/// desktop's compositor (DWM on Windows, GNOME Shell, KWin or a wlroots
/// compositor on Linux), audio, and user apps, while giving overlapping
/// capture diff and NV12 conversion enough threads to avoid pool contention.
pub fn worker_threads(cores: usize) -> usize {
    match cores {
        0..=2 => 1,
        3..=4 => 2,
        5..=8 => 4,
        _ => (cores / 2).min(6),
    }
}

/// Configures the global Rayon thread pool once with OS/compositor headroom.
pub fn reserve_system_headroom() {
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let threads = worker_threads(cores);
    let _ = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build_global();
}

/// Adaptive capture target rate (Hz) for one screen:
/// - Matches the highest connected receiver's real refresh rate (capped by
///   `cap_fps`), so a 60 Hz TV never drives 120 Hz GPU readbacks.
/// - With 2+ active screens, keeps the cursor-focused screen at full rate and
///   smoothly paces unfocused secondary screens (60 Hz for 2 screens, 45 Hz
///   for 3+) so multi-monitor setups stay fluid without saturating the GPU
///   or the compositor.
pub fn capture_fps(
    receiver_hz: Option<u32>,
    cap_fps: u32,
    active_screens: usize,
    has_cursor: bool,
) -> u32 {
    let cap = cap_fps.max(1);
    let floor = cap.min(30);
    let wanted = receiver_hz.unwrap_or(cap).clamp(floor, cap);
    if active_screens <= 1 || has_cursor {
        return wanted;
    }
    let secondary_cap = if active_screens >= 3 { 45 } else { 60 };
    wanted.min(secondary_cap).max(floor)
}

/// Minimum interval between GPU capture readbacks for `fps` Hz (75% of nominal
/// period so ±2–4 ms compositor vsync delivery jitter never drops legitimate
/// 60/120 Hz frames while still cleanly halving a 120 Hz source for a 60 Hz
/// receiver).
pub fn capture_interval(fps: u32) -> Duration {
    let us = 750_000u64 / u64::from(fps.max(1));
    Duration::from_micros(us.max(1))
}

/// Per-screen active state and capture pacing stored inside [`super::Latest`].
pub(crate) struct ScreenLoad {
    active: AtomicBool,
    target_fps: AtomicU32,
}

impl Default for ScreenLoad {
    fn default() -> Self {
        Self {
            active: AtomicBool::new(false),
            target_fps: AtomicU32::new(120),
        }
    }
}

impl ScreenLoad {
    /// Updates whether this screen has connected receivers, maintaining the
    /// process-wide active screen count, and returns the current count.
    pub(crate) fn set_active(&self, now_active: bool) -> usize {
        let prev = self.active.swap(now_active, Ordering::AcqRel);
        match (prev, now_active) {
            (false, true) => ACTIVE_SCREENS.fetch_add(1, Ordering::AcqRel) + 1,
            (true, false) => ACTIVE_SCREENS
                .fetch_sub(1, Ordering::AcqRel)
                .saturating_sub(1),
            _ => ACTIVE_SCREENS.load(Ordering::Acquire),
        }
    }

    /// Stores the current adaptive capture target rate (Hz).
    pub(crate) fn set_target_fps(&self, fps: u32) {
        self.target_fps.store(fps.max(1), Ordering::Relaxed);
    }

    /// Minimum interval between GPU capture readbacks for this screen.
    pub(crate) fn capture_interval(&self) -> Duration {
        capture_interval(self.target_fps.load(Ordering::Relaxed))
    }
}

impl Drop for ScreenLoad {
    fn drop(&mut self) {
        if *self.active.get_mut() {
            ACTIVE_SCREENS.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_threads_leave_headroom_for_compositor() {
        assert_eq!(worker_threads(1), 1);
        assert_eq!(worker_threads(2), 1);
        assert_eq!(worker_threads(4), 2);
        assert_eq!(worker_threads(8), 4);
        assert_eq!(worker_threads(12), 6);
        assert_eq!(worker_threads(24), 6);
    }

    #[test]
    fn capture_fps_follows_receiver_rate_and_paces_secondary_screens() {
        // Single 60 Hz TV never captures at 120 Hz.
        assert_eq!(capture_fps(Some(60), 120, 1, false), 60);
        // Single 120 Hz tablet gets full 120 Hz.
        assert_eq!(capture_fps(Some(120), 120, 1, false), 120);
        // Two active screens: cursor screen keeps 120 Hz, background paces to 60 Hz.
        assert_eq!(capture_fps(Some(120), 120, 2, true), 120);
        assert_eq!(capture_fps(Some(120), 120, 2, false), 60);
        // Three active screens: unfocused secondary paces smoothly to 45 Hz.
        assert_eq!(capture_fps(Some(120), 120, 3, false), 45);
        assert_eq!(capture_fps(Some(120), 120, 3, true), 120);
        // Explicit low --fps cap is always respected.
        assert_eq!(capture_fps(Some(120), 30, 1, true), 30);
    }

    #[test]
    fn capture_interval_leaves_vsync_margin() {
        assert_eq!(capture_interval(60), Duration::from_micros(12_500));
        assert_eq!(capture_interval(120), Duration::from_micros(6_250));
    }

    #[test]
    fn screen_load_tracks_active_count_and_cleans_up_on_drop() {
        let base = ACTIVE_SCREENS.load(Ordering::Acquire);
        {
            let a = ScreenLoad::default();
            let b = ScreenLoad::default();
            assert_eq!(a.set_active(true), base + 1);
            assert_eq!(a.set_active(true), base + 1);
            assert_eq!(b.set_active(true), base + 2);
            assert_eq!(a.set_active(false), base + 1);
        }
        assert_eq!(ACTIVE_SCREENS.load(Ordering::Acquire), base);
    }
}
