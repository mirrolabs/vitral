// SPDX-License-Identifier: AGPL-3.0-only
//! Low-latency touch coalescing and high-resolution frame pacing for Windows
//! touch injection.
//!
//! Coalesces queued same-finger `MOVE` bursts into the latest coordinates and
//! paces frames with phase-appropriate gaps (`0 ms` for fresh `DOWN`, `4 ms`
//! for `MOVE` at ~250 Hz, `2 ms` for `UP`) using a high-resolution waitable
//! timer on Windows so sub-frame waits never quantize to the 15.625 ms OS tick.

use std::collections::VecDeque;
use std::sync::mpsc::Receiver;
#[cfg(windows)]
use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

use vitral_proto::{touch, Message};

/// Minimum interval between consecutive `Touch::MOVE` frames (~250 Hz ceiling):
/// passes 120 Hz tablet/phone touch streams (8.33 ms) untouched even under
/// several milliseconds of Wi-Fi jitter, while still coalescing same-ms bursts.
pub const MOVE_TOUCH_GAP: Duration = Duration::from_millis(4);
/// Brief floor before `Touch::UP` so a release arriving in the same millisecond
/// as the previous `MOVE` does not divide by ~0 dt in Windows touch inertia.
pub const UP_TOUCH_GAP: Duration = Duration::from_millis(2);
/// Minimal spacing for secondary contacts (`DOWN`/`CANCEL` while another finger
/// is active) to avoid `ERROR_NOT_READY` on back-to-back `InjectTouchInput`.
pub const MULTI_TOUCH_GAP: Duration = Duration::from_millis(1);

/// Phase-aware minimum gap before injecting the next touch frame.
pub fn touch_gap(phase: u8, has_active_fingers: bool) -> Duration {
    match phase {
        touch::MOVE => MOVE_TOUCH_GAP,
        touch::UP => UP_TOUCH_GAP,
        _ if has_active_fingers => MULTI_TOUCH_GAP,
        _ => Duration::ZERO,
    }
}

/// Folds consecutive queued `Touch::MOVE` messages for finger `id` into the
/// latest coordinates while preserving strict FIFO order for every other event.
pub fn coalesce_queued_moves(
    id: u32,
    x: &mut i32,
    y: &mut i32,
    size: &mut u16,
    pending: &mut VecDeque<Message>,
    from: &Receiver<Message>,
) {
    while let Some(Message::Touch {
        id: next_id,
        phase: touch::MOVE,
        x: nx,
        y: ny,
        size: ns,
        ..
    }) = pending.front()
    {
        if *next_id != id {
            break;
        }
        *x = *nx;
        *y = *ny;
        *size = *ns;
        pending.pop_front();
    }
    if !pending.is_empty() {
        return;
    }
    while let Ok(next) = from.try_recv() {
        match next {
            Message::Touch {
                id: next_id,
                phase: touch::MOVE,
                x: nx,
                y: ny,
                size: ns,
                ..
            } if next_id == id => {
                *x = nx;
                *y = ny;
                *size = ns;
            }
            other => {
                pending.push_back(other);
                break;
            }
        }
    }
}

/// Remaining delay before the next touch frame may be injected, or `None` when
/// at least `min_gap` has already elapsed since `last_touch`.
pub fn touch_pace_wait(
    last_touch: Option<Instant>,
    now: Instant,
    min_gap: Duration,
) -> Option<Duration> {
    if min_gap.is_zero() {
        return None;
    }
    let prev = last_touch?;
    min_gap
        .checked_sub(now.saturating_duration_since(prev))
        .filter(|d| !d.is_zero())
}

/// Waits for `wait` until the next paced touch slot using Windows' high-res
/// waitable timer (`CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`), folding any newly
/// arriving same-finger `MOVE` coordinates without 15.6 ms OS timer stalls.
#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
pub fn wait_for_touch_slot(
    id: u32,
    phase: u8,
    x: &mut i32,
    y: &mut i32,
    size: &mut u16,
    pending: &mut VecDeque<Message>,
    from: &Receiver<Message>,
    wait: Duration,
    timer: &vitral_win32::timer::HighResTimer,
) {
    let deadline = Instant::now() + wait;
    loop {
        let disconnected = drain_during_wait(id, phase, x, y, size, pending, from);
        if disconnected {
            break;
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            break;
        };
        if remaining.is_zero() {
            break;
        }
        timer.sleep(remaining.min(Duration::from_millis(1)));
    }
    let _ = drain_during_wait(id, phase, x, y, size, pending, from);
}

#[cfg(windows)]
fn drain_during_wait(
    id: u32,
    phase: u8,
    x: &mut i32,
    y: &mut i32,
    size: &mut u16,
    pending: &mut VecDeque<Message>,
    from: &Receiver<Message>,
) -> bool {
    loop {
        match from.try_recv() {
            Ok(Message::Touch {
                id: next_id,
                phase: touch::MOVE,
                x: nx,
                y: ny,
                size: ns,
                ..
            }) if phase == touch::MOVE && pending.is_empty() && next_id == id => {
                *x = nx;
                *y = ny;
                *size = ns;
            }
            Ok(other) => pending.push_back(other),
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => return true,
        }
    }
}

/// Waits for `wait` until the next paced touch slot on non-Windows platforms.
#[cfg(not(windows))]
#[allow(clippy::too_many_arguments)]
pub fn wait_for_touch_slot(
    id: u32,
    phase: u8,
    x: &mut i32,
    y: &mut i32,
    size: &mut u16,
    pending: &mut VecDeque<Message>,
    from: &Receiver<Message>,
    wait: Duration,
) {
    use std::sync::mpsc::RecvTimeoutError;
    let deadline = Instant::now() + wait;
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        if remaining.is_zero() {
            break;
        }
        match from.recv_timeout(remaining) {
            Ok(Message::Touch {
                id: next_id,
                phase: touch::MOVE,
                x: nx,
                y: ny,
                size: ns,
                ..
            }) if phase == touch::MOVE && pending.is_empty() && next_id == id => {
                *x = nx;
                *y = ny;
                *size = ns;
            }
            Ok(other) => pending.push_back(other),
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    fn touch_msg(id: u32, phase: u8, x: i32, y: i32, size: u16) -> Message {
        Message::Touch {
            output: 0,
            id,
            phase,
            x,
            y,
            size,
        }
    }

    #[test]
    fn queued_same_finger_moves_coalesce_without_reordering_up_or_other_events() {
        let (tx, rx) = mpsc::channel();
        tx.send(touch_msg(1, touch::MOVE, 100, 380, 12)).unwrap();
        tx.send(touch_msg(1, touch::MOVE, 100, 340, 14)).unwrap();
        tx.send(touch_msg(1, touch::UP, 100, 340, 14)).unwrap();
        tx.send(touch_msg(2, touch::DOWN, 200, 200, 10)).unwrap();

        let mut pending = VecDeque::new();
        let (mut x, mut y, mut size) = (100, 420, 10);
        coalesce_queued_moves(1, &mut x, &mut y, &mut size, &mut pending, &rx);

        assert_eq!((x, y, size), (100, 340, 14));
        assert_eq!(pending.len(), 1);
        assert_eq!(
            pending.pop_front(),
            Some(touch_msg(1, touch::UP, 100, 340, 14))
        );
        assert_eq!(
            rx.try_recv().ok(),
            Some(touch_msg(2, touch::DOWN, 200, 200, 10))
        );
    }

    #[test]
    fn coalescing_stops_at_different_finger_move_in_pending() {
        let (_tx, rx) = mpsc::channel();
        let mut pending = VecDeque::from([
            touch_msg(1, touch::MOVE, 10, 20, 8),
            touch_msg(2, touch::MOVE, 50, 60, 8),
            touch_msg(1, touch::MOVE, 30, 40, 8),
        ]);
        let (mut x, mut y, mut size) = (0, 0, 8);
        coalesce_queued_moves(1, &mut x, &mut y, &mut size, &mut pending, &rx);

        assert_eq!((x, y, size), (10, 20, 8));
        assert_eq!(pending.len(), 2);
        assert_eq!(pending[0], touch_msg(2, touch::MOVE, 50, 60, 8));
    }

    #[test]
    fn touch_gap_is_zero_for_fresh_down_and_tight_for_move_and_up() {
        assert_eq!(touch_gap(touch::DOWN, false), Duration::ZERO);
        assert_eq!(touch_gap(touch::DOWN, true), MULTI_TOUCH_GAP);
        assert_eq!(touch_gap(touch::MOVE, true), MOVE_TOUCH_GAP);
        assert_eq!(touch_gap(touch::UP, true), UP_TOUCH_GAP);
        assert_eq!(touch_gap(touch::CANCEL, false), Duration::ZERO);
    }

    #[test]
    fn touch_pace_wait_enforces_minimum_gap_and_passes_zero_immediately() {
        let t0 = Instant::now();
        assert_eq!(touch_pace_wait(None, t0, MOVE_TOUCH_GAP), None);
        assert_eq!(touch_pace_wait(Some(t0), t0, Duration::ZERO), None);
        assert_eq!(
            touch_pace_wait(Some(t0), t0 + Duration::from_millis(1), MOVE_TOUCH_GAP),
            Some(Duration::from_millis(3))
        );
        assert_eq!(
            touch_pace_wait(Some(t0), t0 + MOVE_TOUCH_GAP, MOVE_TOUCH_GAP),
            None
        );
    }
}
