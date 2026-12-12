// SPDX-License-Identifier: AGPL-3.0-only
//! Pacing and sending of cursor updates for each connected receiver.
//!
//! Over WebTransport, `CursorMove` travels in unreliable UDP datagrams with
//! zero head-of-line blocking and runs at the full 250 Hz capture rate.
//! Over a reliable stream (such as USB ADB WebSocket), flushing 250 tiny TCP
//! records per second contends with video frames, audio packets, and the
//! browser worker. Pacing position-only moves to the receiver's display
//! refresh rate (90–120 Hz) keeps the cursor crisp while eliminating the
//! flush storm, and still sends visibility, shape, caret, and final resting
//! positions without delay.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::Connected;
use crate::screen::latest::{CursorImage, Latest, Pointer};
use crate::Result;

/// Minimum cursor rate kept even on 60 Hz displays so scanout phase stays low.
const MIN_HZ: u32 = 90;
/// Upper cap for reliable-stream cursor flushes (matches 120 Hz displays 1:1).
const MAX_HZ: u32 = 120;

/// What changed of the cursor since it was last considered.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct CursorChange {
    /// The pointer moved, or its visibility or caret changed.
    pub(super) pointer: bool,
    /// The device resized its cursor.
    pub(super) resized: bool,
    /// The cursor's picture changed since it was last sent.
    pub(super) image: bool,
}

/// Which lane carries the receiver's cursor moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Lane {
    /// Unreliable datagrams, never throttled.
    Datagram,
    /// The reliable link, paced to the display's refresh rate.
    Reliable,
}

/// Per-receiver cursor pacing and shape generation state.
#[derive(Default)]
pub(super) struct CursorPace {
    last_flush: Option<Instant>,
    last_visible: bool,
    last_caret: Option<(i32, i32, u16, u16)>,
    /// Generation of the last `CursorImage` handed to `DeviceCursor::send`.
    sent_image_gen: u64,
    /// True when a position-only update was coalesced and awaits the next tick.
    pending: bool,
}

impl CursorPace {
    /// Minimum interval between reliable-stream position-only cursor flushes.
    pub(super) fn interval(display_rate: Option<u32>) -> Duration {
        let hz = display_rate.unwrap_or(MAX_HZ).clamp(MIN_HZ, MAX_HZ);
        Duration::from_micros(1_000_000 / u64::from(hz))
    }

    /// Whether the cursor should be flushed at `now`, updating pacing state.
    pub(super) fn should_send(
        &mut self,
        now: Instant,
        lane: Lane,
        change: CursorChange,
        pointer: &Pointer,
        display_rate: Option<u32>,
    ) -> bool {
        let CursorChange {
            pointer: changed,
            resized,
            image: image_changed,
        } = change;
        if lane == Lane::Datagram {
            if changed || resized || self.pending {
                self.mark_sent(now, pointer);
                return true;
            }
            return false;
        }
        let step = Self::interval(display_rate);
        let due = self
            .last_flush
            .is_none_or(|t| now.saturating_duration_since(t) >= step);
        if changed || resized {
            let urgent = resized
                || image_changed
                || pointer.visible != self.last_visible
                || pointer.caret != self.last_caret;
            if urgent || due {
                self.mark_sent(now, pointer);
                return true;
            }
            self.pending = true;
            return false;
        }
        if self.pending && due {
            self.mark_sent(now, pointer);
            return true;
        }
        false
    }

    /// Maximum wait before a coalesced resting cursor position must be flushed.
    pub(super) fn wait_cap(&self, now: Instant, display_rate: Option<u32>) -> Option<Duration> {
        if !self.pending {
            return None;
        }
        let step = Self::interval(display_rate);
        let elapsed = self
            .last_flush
            .map_or(step, |t| now.saturating_duration_since(t));
        Some(step.saturating_sub(elapsed).max(Duration::from_millis(1)))
    }

    fn mark_sent(&mut self, now: Instant, pointer: &Pointer) {
        self.pending = false;
        self.last_flush = Some(now);
        self.last_visible = pointer.visible;
        self.last_caret = pointer.caret;
    }
}

/// Bounds `latest.take`'s timeout so coalesced cursor moves or pending pace
/// sweeps/bands flush promptly without waiting for keep-alive.
pub(super) fn wait_timeout(connected: &[Connected], default: Duration) -> Duration {
    let now = Instant::now();
    let pending = connected
        .iter()
        .any(|c| !c.pace.idle())
        .then_some(Duration::from_millis(8));
    connected
        .iter()
        .filter_map(|c| c.cursor_pace.wait_cap(now, c.receiver.display_rate))
        .chain(pending)
        .min()
        .map_or(default, |cap| cap.min(default))
}

/// Keeps `c`'s direct WebTransport cursor datagram sink synchronized with its
/// flow-control hold state and harvests its datagram counts for `--stats`.
pub(super) fn sync_fast(c: &mut Connected, latest: &Arc<Latest>, pointer: &Pointer) {
    if c.size.is_none() {
        return;
    }
    let held = c.receiver.cursor_held(c.receiver.output());
    if let Some(guard) = &c.fast_cursor {
        let (moves, bytes) = guard.take_stats();
        c.receiver.stats.cursor += moves;
        c.receiver.stats.bytes += bytes;
        guard.set_held(held);
        if !guard.is_active() {
            c.fast_cursor = None;
        }
        return;
    }
    if let Some((writer, part, output)) = c.receiver.fast_cursor() {
        let initial = Some((pointer.x, pointer.y, pointer.visible));
        let guard = latest.attach_fast_cursor(output, writer, part, initial);
        guard.set_held(held);
        c.fast_cursor = Some(guard);
    }
}

/// Latest cursor state for one iteration of the serving loop.
pub(super) struct CursorFrame<'a> {
    pub(super) now: Instant,
    pub(super) changed: bool,
    pub(super) pointer: &'a Pointer,
    pub(super) image: Option<(u64, &'a CursorImage)>,
}

/// Sends the cursor before a frame for an already-sized receiver, or does
/// nothing for a new receiver (which receives its cursor right after its first
/// frame).
pub(super) fn before_frame(
    c: &mut Connected,
    latest: &Arc<Latest>,
    new_receiver: bool,
    frame: &CursorFrame<'_>,
) -> Result<()> {
    let resized = c
        .cursor
        .set_size(crate::screen::cursor_size::cursor_size(&c.receiver.device));
    if new_receiver {
        Ok(())
    } else {
        maybe_send(
            c,
            latest,
            frame.now,
            frame.changed,
            resized,
            frame.pointer,
            frame.image,
        )
    }
}

/// Sends the initial cursor right after a new receiver announces its size.
pub(super) fn after_first_frame(
    c: &mut Connected,
    latest: &Arc<Latest>,
    new_receiver: bool,
    frame: &CursorFrame<'_>,
) -> Result<()> {
    if new_receiver && c.size.is_some() {
        send_now(c, latest, frame.pointer, frame.image, true)
    } else {
        Ok(())
    }
}

/// Sends a cursor update if due under this receiver's pacing rules.
///
/// When `c` has an active direct datagram sink, position moves already went
/// straight from [`Latest::point`]; this path only sends cursor bitmap changes,
/// resizes, and text-caret updates so no stale `CursorMove` overwrites them.
#[allow(clippy::too_many_arguments)]
pub(super) fn maybe_send(
    c: &mut Connected,
    latest: &Arc<Latest>,
    now: Instant,
    changed: bool,
    resized: bool,
    pointer: &Pointer,
    image: Option<(u64, &CursorImage)>,
) -> Result<()> {
    sync_fast(c, latest, pointer);
    if c.size.is_none() || c.receiver.cursor_held(c.receiver.output()) {
        return Ok(());
    }
    let image_changed = image.is_some_and(|(gen, _)| gen != c.cursor_pace.sent_image_gen);
    if c.fast_cursor.as_ref().is_some_and(|g| g.is_active()) {
        let caret_changed = pointer.caret != c.cursor_pace.last_caret;
        let send_img = image.is_some() && (resized || image_changed);
        if !send_img && !caret_changed {
            return Ok(());
        }
        if send_img {
            if let Some((gen, i)) = image {
                c.cursor.send(i, &mut c.receiver.engine)?;
                c.cursor_pace.sent_image_gen = gen;
            }
        }
        if caret_changed {
            let output = c.receiver.output();
            c.receiver.engine.place_caret(output, pointer.caret)?;
            c.cursor_pace.last_caret = pointer.caret;
        }
        return c.receiver.send_cursor();
    }
    let change = CursorChange {
        pointer: changed,
        resized,
        image: image_changed,
    };
    let lane = match c.receiver.uses_cursor_datagrams() {
        true => Lane::Datagram,
        false => Lane::Reliable,
    };
    if !c
        .cursor_pace
        .should_send(now, lane, change, pointer, c.receiver.display_rate)
    {
        return Ok(());
    }
    send_now(c, latest, pointer, image, resized)
}

/// Sends the cursor at once, apart from the picture; only re-sends the cursor
/// bitmap when its generation changed or the device resized its cursor.
pub(super) fn send_now(
    c: &mut Connected,
    latest: &Arc<Latest>,
    pointer: &Pointer,
    image: Option<(u64, &CursorImage)>,
    resized: bool,
) -> Result<()> {
    if c.size.is_none() {
        return Ok(());
    }
    if let Some((gen, i)) = image {
        if resized || gen != c.cursor_pace.sent_image_gen {
            c.cursor.send(i, &mut c.receiver.engine)?;
            c.cursor_pace.sent_image_gen = gen;
        }
    }
    let output = c.receiver.output();
    let engine = &mut c.receiver.engine;
    engine.move_cursor(output, pointer.x, pointer.y, pointer.visible)?;
    engine.place_caret(output, pointer.caret)?;
    c.cursor_pace.mark_sent(Instant::now(), pointer);
    c.receiver.send_cursor()?;
    sync_fast(c, latest, pointer);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lane(datagram: bool) -> Lane {
        match datagram {
            true => Lane::Datagram,
            false => Lane::Reliable,
        }
    }

    fn change(pointer: bool, resized: bool, image: bool) -> CursorChange {
        CursorChange {
            pointer,
            resized,
            image,
        }
    }

    fn ptr(x: i32, y: i32, visible: bool) -> Pointer {
        Pointer {
            x,
            y,
            visible,
            image: None,
            caret: None,
        }
    }

    #[test]
    fn datagram_lane_is_never_throttled() {
        let mut pace = CursorPace::default();
        let t0 = Instant::now();
        for i in 0..5 {
            let t = t0 + Duration::from_millis(i * 2);
            assert!(pace.should_send(
                t,
                lane(true),
                change(true, false, false),
                &ptr(i as i32, 0, true),
                Some(60),
            ));
            assert_eq!(pace.wait_cap(t, Some(60)), None);
        }
    }

    #[test]
    fn reliable_stream_paces_motion_and_flushes_resting_position() {
        let mut pace = CursorPace::default();
        let t0 = Instant::now();
        assert!(pace.should_send(
            t0,
            lane(false),
            change(true, false, false),
            &ptr(10, 10, true),
            Some(120),
        ));
        let t1 = t0 + Duration::from_millis(4);
        assert!(!pace.should_send(
            t1,
            lane(false),
            change(true, false, false),
            &ptr(20, 10, true),
            Some(120),
        ));
        assert!(pace.wait_cap(t1, Some(120)).is_some());
        let t2 = t0 + Duration::from_millis(9);
        assert!(pace.should_send(
            t2,
            lane(false),
            change(false, false, false),
            &ptr(20, 10, true),
            Some(120),
        ));
        assert_eq!(pace.wait_cap(t2, Some(120)), None);
    }

    #[test]
    fn urgent_cursor_changes_bypass_pacing() {
        let mut pace = CursorPace::default();
        let t0 = Instant::now();
        assert!(pace.should_send(
            t0,
            lane(false),
            change(true, false, false),
            &ptr(10, 10, true),
            Some(120),
        ));
        let t1 = t0 + Duration::from_millis(2);
        assert!(pace.should_send(
            t1,
            lane(false),
            change(true, false, true),
            &ptr(11, 10, true),
            Some(120),
        ));
        let t2 = t0 + Duration::from_millis(4);
        assert!(pace.should_send(
            t2,
            lane(false),
            change(true, false, false),
            &ptr(12, 10, false),
            Some(120),
        ));
    }
}
