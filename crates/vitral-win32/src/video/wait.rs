// SPDX-License-Identifier: AGPL-3.0-only
//! High-resolution sub-millisecond wait timer for polling asynchronous Media
//! Foundation hardware encoders without hitting Windows' default 15.6 ms
//! `thread::sleep` timer quantum.

use std::thread;
use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, SetWaitableTimer, WaitForSingleObject,
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS,
};

/// Half-millisecond relative interval in 100 ns units (negative = relative).
const HALF_MS_100NS: i64 = -5_000;
/// Fallback safety timeout for `WaitForSingleObject` in milliseconds.
const WAIT_CAP_MS: u32 = 2;
/// Minimum smoothed encode latency (us) before taking a single coarse initial
/// sleep ahead of 0.5 ms polls.
const COARSE_THRESHOLD_US: u64 = 2_000;
/// Maximum coarse initial sleep (us), keeping fast skip frames responsive.
const COARSE_CAP_US: u64 = 4_000;

/// Updates an exponential moving average (1/8 weight) of encode duration in us.
pub(super) fn update_ema(prev_us: u64, sample_us: u64) -> u64 {
    if prev_us == 0 {
        sample_us
    } else {
        (prev_us.saturating_mul(7).saturating_add(sample_us)) / 8
    }
}

/// Computes an optional coarse initial wait (half the smoothed encode duration,
/// capped at 4 ms and `remaining`) to cut kernel timer wakeups on hardware
/// encoders that consistently take several milliseconds per picture.
pub(super) fn initial_wait(ema_us: u64, remaining: Duration) -> Option<Duration> {
    if ema_us < COARSE_THRESHOLD_US {
        return None;
    }
    let sleep = Duration::from_micros((ema_us / 2).min(COARSE_CAP_US)).min(remaining);
    (sleep >= Duration::from_micros(500)).then_some(sleep)
}

/// A reusable Windows high-resolution waitable timer, falling back to
/// `thread::sleep(1 ms)` on older Windows versions that lack the flag.
pub(super) struct Waiter {
    timer: Option<HANDLE>,
}

// SAFETY: a Win32 waitable timer handle is a kernel object that may be armed,
// waited on, and closed from any thread; `&mut self` serializes its use.
unsafe impl Send for Waiter {}

impl Waiter {
    pub(super) fn new() -> Self {
        // SAFETY: creates an unnamed synchronization timer with no security
        // descriptor; owned by `self` and closed once in `Drop`.
        let timer = unsafe {
            CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
        }
        .ok();
        Self { timer }
    }

    /// Waits briefly (~0.5 ms) for the hardware encoder to produce its next
    /// event without spinning a CPU core or quantizing to 15.6 ms ticks.
    pub(super) fn wait_brief(&self) {
        self.wait_100ns(HALF_MS_100NS, WAIT_CAP_MS);
    }

    /// Waits for `duration` using the high-resolution waitable timer.
    pub(super) fn wait_for(&self, duration: Duration) {
        let ticks = (duration.as_nanos() / 100).clamp(1, 1_000_000) as i64;
        let cap_ms = (duration.as_millis().min(100) as u32).saturating_add(WAIT_CAP_MS);
        self.wait_100ns(-ticks, cap_ms);
    }

    fn wait_100ns(&self, due: i64, cap_ms: u32) {
        let Some(handle) = self.timer else {
            thread::sleep(Duration::from_millis(1));
            return;
        };
        // SAFETY: `handle` is an open waitable timer owned by `self`, and
        // `&due` points to a valid `i64` for the duration of the call.
        let armed = unsafe { SetWaitableTimer(handle, &due, 0, None, None, false) }.is_ok();
        if armed {
            // SAFETY: `handle` is an open waitable timer owned by `self`.
            let _ = unsafe { WaitForSingleObject(handle, cap_ms) };
        } else {
            thread::sleep(Duration::from_millis(1));
        }
    }
}

impl Drop for Waiter {
    fn drop(&mut self) {
        if let Some(handle) = self.timer.take() {
            // SAFETY: `handle` was created by `CreateWaitableTimerExW` and is
            // closed once here.
            let _ = unsafe { CloseHandle(handle) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive_initial_wait_skips_fast_encodes_and_caps_slow_ones() {
        assert_eq!(initial_wait(0, Duration::from_millis(100)), None);
        assert_eq!(initial_wait(1_500, Duration::from_millis(100)), None);
        assert_eq!(
            initial_wait(6_000, Duration::from_millis(100)),
            Some(Duration::from_millis(3))
        );
        assert_eq!(
            initial_wait(14_000, Duration::from_millis(100)),
            Some(Duration::from_millis(4))
        );
        assert_eq!(
            initial_wait(10_000, Duration::from_millis(2)),
            Some(Duration::from_millis(2))
        );
        assert_eq!(initial_wait(10_000, Duration::from_micros(200)), None);
    }

    #[test]
    fn ema_initializes_from_first_sample_and_smooths() {
        assert_eq!(update_ema(0, 9_000), 9_000);
        assert_eq!(update_ema(8_000, 16_000), 9_000);
    }
}
