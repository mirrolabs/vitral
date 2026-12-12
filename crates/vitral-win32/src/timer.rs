// SPDX-License-Identifier: AGPL-3.0-only
//! High-resolution per-thread waitable timer on Windows 10/11.
//!
//! Without raising the global system timer period (`timeBeginPeriod`), standard
//! `std::thread::sleep(Duration::from_millis(4))` quantizes to the default
//! 15.625 ms Windows scheduler tick (~64 Hz). `CreateWaitableTimerExW` with
//! `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION` gives sub-millisecond wakeups for
//! just this thread without forcing global 1 ms power interrupts across the OS.

use std::ptr::null;
use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, SetWaitableTimer, WaitForSingleObject,
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE, TIMER_ALL_ACCESS,
};

/// A high-resolution waitable timer owned by one polling thread.
pub struct HighResTimer {
    handle: Option<HANDLE>,
}

impl HighResTimer {
    /// Creates a high-resolution waitable timer, falling back to `std::thread::sleep`
    /// if the Windows build does not support `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`.
    pub fn new() -> Self {
        // SAFETY: no pointers are dereferenced (null security/name), and the
        // returned handle is owned by `Self` and closed in `Drop`.
        let handle = unsafe {
            CreateWaitableTimerExW(
                None,
                PCWSTR(null()),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
        }
        .ok();
        Self { handle }
    }

    /// Sleeps for `duration` with high resolution when available.
    pub fn sleep(&self, duration: Duration) {
        let Some(handle) = self.handle else {
            std::thread::sleep(duration);
            return;
        };
        // Relative due time in negative 100-nanosecond intervals.
        let ticks = (duration.as_nanos() / 100).clamp(1, i64::MAX as u128) as i64;
        let due_time = -ticks;
        // SAFETY: `handle` is a live waitable timer handle owned by `self`,
        // `due_time` is a valid local `i64` pointer read synchronously by
        // `SetWaitableTimer`, and no completion routine is registered.
        let armed = unsafe { SetWaitableTimer(handle, &due_time, 0, None, None, false) }.is_ok();
        if !armed {
            std::thread::sleep(duration);
            return;
        }
        // SAFETY: `handle` is a valid armed waitable timer handle owned by `self`.
        unsafe { WaitForSingleObject(handle, INFINITE) };
    }
}

impl Default for HighResTimer {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for HighResTimer {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            // SAFETY: `handle` was returned by `CreateWaitableTimerExW` and is
            // closed exactly once here on drop.
            let _ = unsafe { CloseHandle(handle) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn high_res_timer_wakes_promptly() {
        let timer = HighResTimer::new();
        let start = Instant::now();
        timer.sleep(Duration::from_millis(4));
        assert!(start.elapsed() < Duration::from_millis(50));
    }
}
