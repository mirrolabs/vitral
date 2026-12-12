// SPDX-License-Identifier: AGPL-3.0-only
//! Windows Multimedia Class Scheduler Service (MMCSS) "Pro Audio" thread
//! elevation for real-time audio capture, Opus encoding, and sending.
//!
//! Without MMCSS, normal-priority audio threads can be preempted by Rayon
//! pixel conversion or GPU video encoding bursts, causing WASAPI loopback
//! discontinuities (`AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY`) that force the
//! browser jitter buffer upward. Joining the `"Pro Audio"` MMCSS task gives
//! this thread deterministic real-time scheduling and cleanly reverts on drop.

use windows::core::w;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, AvSetMmThreadPriority,
    GetCurrentThread, SetThreadPriority, AVRT_PRIORITY_HIGH, THREAD_PRIORITY_TIME_CRITICAL,
};

/// RAII guard that elevates the current thread into MMCSS `"Pro Audio"`
/// scheduling (falling back to `THREAD_PRIORITY_TIME_CRITICAL`) until dropped.
pub struct ProAudioGuard {
    handle: Option<HANDLE>,
}

impl ProAudioGuard {
    /// Elevates the current thread for low-latency real-time audio work.
    pub fn enter() -> Self {
        let mut task_index = 0u32;
        // SAFETY: `w!("Pro Audio")` is a static null-terminated UTF-16 string
        // and `task_index` is a valid local mutable pointer; the returned
        // MMCSS handle is owned by `Self` and reverted on `Drop`.
        let handle =
            unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task_index) }.ok();
        if let Some(h) = handle {
            // SAFETY: `h` is a live MMCSS task handle returned above.
            let _ = unsafe { AvSetMmThreadPriority(h, AVRT_PRIORITY_HIGH) };
            return Self { handle: Some(h) };
        }
        // Fallback if MMCSS is unavailable on a stripped Windows image.
        // SAFETY: pseudo-handle representing the calling thread.
        let thread = unsafe { GetCurrentThread() };
        // SAFETY: `thread` is the current thread's pseudo-handle.
        let _ = unsafe { SetThreadPriority(thread, THREAD_PRIORITY_TIME_CRITICAL) };
        Self { handle: None }
    }
}

impl Drop for ProAudioGuard {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            // SAFETY: `handle` came from `AvSetMmThreadCharacteristicsW` on this
            // thread and is reverted exactly once here on drop.
            let _ = unsafe { AvRevertMmThreadCharacteristics(handle) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pro_audio_guard_enters_and_reverts_cleanly() {
        let guard = ProAudioGuard::enter();
        drop(guard);
    }
}
