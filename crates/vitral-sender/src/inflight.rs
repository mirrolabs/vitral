// SPDX-License-Identifier: AGPL-3.0-only
//! The bytes on their way to a receiver: frames sent and not acknowledged.
//!
//! Counting frames alone let several large ones queue on the link: the
//! opening of a menu with a translucent, blurred background is some hundred
//! kilobytes a picture, and with six in flight the receiver saw the menu
//! open only once all had arrived, one after another. Once [`BUDGET`] bytes
//! are on their way, no other frame goes: what changes meanwhile merges
//! into the next frame, which brings the latest picture as soon as the link
//! is free. Small frames (typing, a cursor, a menu of flat colours) are not
//! held back.
//!
//! A second frame may always follow the first, however large: with one at
//! a time, the link stood idle for a whole round trip, and the receiver's
//! decoding, after each frame, and a video of 170 KB pictures reached a
//! phone at 19 of its 31 pictures a second. Two keep the link busy while
//! the receiver works, and hold back at most one picture.

use std::collections::VecDeque;

/// The bytes that may be on their way before another frame waits, at the
/// least: over a longer round trip, what [`RATE`] carries in it.
const BUDGET: usize = 96 * 1024;
/// Frames that may be on their way whatever their size: one travelling
/// while the receiver decodes the one before.
const ALWAYS: usize = 2;
/// The rate, in bytes a second, the budget keeps up with over a long round
/// trip: 50 Mbit/s, so that a link with more latency is not held below it.
const RATE: u64 = 50_000_000 / 8;

/// The bytes that may wait on this side of the link, not yet taken by the
/// network, before another frame waits: more queued there only arrives
/// later, behind the rest.
const QUEUED_MOST: usize = 256 * 1024;

/// True if a link with `waiting` bytes not yet taken by the network takes
/// another frame now; else what changes merges into the next one.
pub fn link_takes(waiting: usize) -> bool {
    waiting <= QUEUED_MOST
}

/// The bytes that may be on their way before another frame waits, over a
/// link whose shortest round trip is `trip_us` microseconds, if known.
pub fn most_bytes(trip_us: Option<u64>) -> usize {
    let over_trip = trip_us.map_or(0, |us| (RATE * us / 1_000_000) as usize);
    BUDGET.max(over_trip)
}

/// The frames sent and not acknowledged: output, number, bytes, and
/// whether nothing waited to go after it.
#[derive(Debug, Default)]
pub struct InFlight {
    frames: VecDeque<(u16, u64, usize, bool)>,
    bytes: usize,
}

impl InFlight {
    /// Frame `seq` of `output` went, `bytes` long; `limited` if nothing
    /// waited to go after it.
    pub fn sent(&mut self, output: u16, seq: u64, bytes: usize, limited: bool) {
        self.frames.push_back((output, seq, bytes, limited));
        self.bytes += bytes;
    }

    /// The receiver acknowledged frame `seq` of `output`, and so every
    /// earlier one of that output. Returns the frames that freed, if any
    /// did: their bytes, and whether nothing waited to go after any of
    /// them.
    pub fn acked(&mut self, output: u16, seq: u64) -> Option<crate::rate::Sent> {
        let bytes = &mut self.bytes;
        let mut freed: Option<crate::rate::Sent> = None;
        self.frames.retain(|&(o, s, b, limited)| {
            let done = o == output && s <= seq;
            if done {
                *bytes -= b;
                let all = freed.get_or_insert(crate::rate::Sent {
                    bytes: 0,
                    limited: true,
                });
                all.bytes += b;
                all.limited &= limited;
            }
            !done
        });
        freed
    }

    /// The bytes on their way.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// True if another frame may go now, over a link whose shortest round
    /// trip is `trip_us` microseconds, if known.
    pub fn room(&self, trip_us: Option<u64>) -> bool {
        self.frames.len() < ALWAYS || self.bytes < most_bytes(trip_us)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_that_holds_much_unsent_takes_no_frame() {
        assert!(link_takes(0) && link_takes(QUEUED_MOST));
        assert!(!link_takes(QUEUED_MOST + 1));
    }

    #[test]
    fn large_frames_go_two_at_a_time_and_small_ones_flow() {
        let mut f = InFlight::default();
        assert!(f.room(None));
        // Small frames, many on their way.
        for seq in 1..=5 {
            f.sent(0, seq, 9_000, false);
        }
        assert!(f.room(None));
        assert!(f.acked(0, 5).is_some());
        assert!(f.room(None));
        // One large frame: a second may follow it, to keep the link busy
        // while the receiver decodes the first; a third waits.
        f.sent(0, 6, 400_000, false);
        assert!(f.room(None));
        f.sent(0, 7, 400_000, false);
        assert!(!f.room(None));
        // An acknowledgement of another output frees nothing.
        assert!(f.acked(1, 7).is_none());
        assert!(!f.room(None));
        assert_eq!(f.acked(0, 6).map(|s| s.bytes), Some(400_000));
        assert!(f.room(None));
        assert!(f.acked(0, 7).is_some());
        // An empty frame acknowledged later frees nothing.
        assert!(f.acked(0, 7).is_none());
        // Over a 100 ms round trip, 625 KB may be on their way.
        f.sent(0, 8, 400_000, false);
        f.sent(0, 9, 100_000, false);
        assert!(f.room(Some(100_000)));
        assert!(!f.room(Some(5_000)));
    }
}
