// SPDX-License-Identifier: AGPL-3.0-only
//! The link of the simulation ([`super`]): frames queue for a bottleneck of a
//! fixed rate, arrive half a round trip and some jitter after they left it,
//! and are acknowledged half a round trip later; and the receiver, which
//! composes each frame as it arrives and shows, tile by tile, either the
//! video's picture or its exact layer.

use std::collections::VecDeque;
use std::time::Duration;

use vitral_proto::Rect;

use crate::motion::TILE;

/// What the link carries, and how long a frame takes beside its bytes.
#[derive(Debug, Clone, Copy)]
pub(in crate::screen::serve) struct Wire {
    /// The bottleneck's rate, in bytes a second.
    pub bytes_per_second: f64,
    /// The shortest round trip.
    pub trip: Duration,
    /// The most a frame's round trip adds to it, at random.
    pub jitter: Duration,
}

impl Wire {
    /// A calm Wi-Fi link to a phone: 80 Mbit/s, a round trip of 5 to 11 ms.
    pub(in crate::screen::serve) fn calm() -> Self {
        Self {
            bytes_per_second: 80e6 / 8.0,
            trip: Duration::from_millis(5),
            jitter: Duration::from_millis(6),
        }
    }
}

/// One frame: what it carries to the receiver.
#[derive(Debug, Default)]
pub(super) struct Frame {
    pub bytes: usize,
    /// Exact updates, each with the number of the picture read for it.
    pub exact: Vec<(Rect, u32)>,
    /// The video's tiles and whether its layer is hidden, as sent.
    pub mask: Vec<bool>,
    pub hidden: bool,
    /// The number of the picture the video's frame shows, if it carries one.
    pub video: Option<u32>,
}

/// A frame on its way, and when it arrives and is acknowledged.
struct OnWay {
    seq: u64,
    sent: Duration,
    arrives: Duration,
    acked: Duration,
    frame: Frame,
}

/// The link and the frames on it.
pub(super) struct Link {
    wire: Wire,
    /// When the bottleneck is free again.
    free: Duration,
    last_arrival: Duration,
    on_way: VecDeque<OnWay>,
    /// Frames arrived, waiting for their acknowledgement.
    arrived: VecDeque<(u64, Duration, Duration)>,
    seq: u64,
}

impl Link {
    pub(super) fn new(wire: Wire) -> Self {
        Self {
            wire,
            free: Duration::ZERO,
            last_arrival: Duration::ZERO,
            on_way: VecDeque::new(),
            arrived: VecDeque::new(),
            seq: 0,
        }
    }

    /// Sends `frame` at `now`; returns its number.
    pub(super) fn send(&mut self, now: Duration, frame: Frame) -> u64 {
        self.seq += 1;
        let start = self.free.max(now);
        self.free =
            start + Duration::from_secs_f64(frame.bytes as f64 / self.wire.bytes_per_second);
        // A jitter of its own for each frame, the same from run to run.
        let spread = (self.seq.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 40) % 1000;
        let jitter = self.wire.jitter * spread as u32 / 1000;
        let arrives = (self.free + self.wire.trip / 2 + jitter).max(self.last_arrival);
        self.last_arrival = arrives;
        let acked = arrives + self.wire.trip / 2;
        self.on_way.push_back(OnWay {
            seq: self.seq,
            sent: now,
            arrives,
            acked,
            frame,
        });
        self.seq
    }

    /// The bytes waiting at `now` for the bottleneck: not yet taken by the
    /// network.
    pub(super) fn queued(&self, now: Duration) -> usize {
        (self.free.saturating_sub(now).as_secs_f64() * self.wire.bytes_per_second) as usize
    }

    /// The frames that arrive by `now`, in order.
    pub(super) fn arrivals(&mut self, now: Duration) -> Vec<(Duration, Frame)> {
        let mut out = Vec::new();
        while self.on_way.front().is_some_and(|f| f.arrives <= now) {
            let Some(f) = self.on_way.pop_front() else {
                break;
            };
            self.arrived.push_back((f.seq, f.sent, f.acked));
            out.push((f.arrives, f.frame));
        }
        out
    }

    /// The acknowledgements that come back by `now`: each frame's number and
    /// round trip.
    pub(super) fn acks(&mut self, now: Duration) -> Vec<(u64, Duration)> {
        let mut out = Vec::new();
        while self.arrived.front().is_some_and(|&(_, _, at)| at <= now) {
            if let Some((seq, sent, at)) = self.arrived.pop_front() {
                out.push((seq, at - sent));
            }
        }
        out
    }

    /// Frames sent and not acknowledged.
    pub(super) fn unacknowledged(&self) -> usize {
        self.on_way.len() + self.arrived.len()
    }
}

/// What the receiver shows: its exact layer, row by row in each column of
/// tiles, and its video layer, by the number of the picture each shows.
pub(super) struct Receiver {
    columns: u32,
    rows: u32,
    height: u32,
    /// For each row of pixels and column of tiles, the picture its exact
    /// pixels are of.
    exact: Vec<u32>,
    mask: Vec<bool>,
    hidden: bool,
    video: Option<u32>,
}

impl Receiver {
    /// A receiver of a screen of `w` by `h` that shows picture 0 exactly.
    pub(super) fn new(w: u32, h: u32) -> Self {
        let (columns, rows) = (w.div_ceil(TILE), h.div_ceil(TILE));
        Self {
            columns,
            rows,
            height: h,
            exact: vec![0; (h * columns) as usize],
            mask: vec![false; (columns * rows) as usize],
            hidden: true,
            video: None,
        }
    }

    /// Composes `frame`.
    pub(super) fn compose(&mut self, frame: Frame) {
        for (r, picture) in frame.exact {
            for y in r.y..(r.y + r.h).min(self.height) {
                for column in r.x / TILE..(r.x + r.w).div_ceil(TILE).min(self.columns) {
                    let at = &mut self.exact[(y * self.columns + column) as usize];
                    *at = (*at).max(picture);
                }
            }
        }
        if frame.mask.len() == self.mask.len() {
            self.mask = frame.mask;
        }
        self.hidden = frame.hidden;
        self.video = frame.video.or(self.video);
    }

    /// The picture tile `i` shows, and whether it shows it exactly.
    pub(super) fn shows(&self, i: usize) -> (u32, bool) {
        if !self.hidden && self.mask[i] {
            if let Some(video) = self.video {
                return (video, false);
            }
        }
        let (column, row) = (i as u32 % self.columns, i as u32 / self.columns);
        let rows = row * TILE..((row + 1) * TILE).min(self.height);
        let oldest = rows
            .map(|y| self.exact[(y * self.columns + column) as usize])
            .min()
            .unwrap_or(0);
        (oldest, true)
    }

    /// The number of tiles.
    pub(super) fn tiles(&self) -> usize {
        (self.columns * self.rows) as usize
    }
}
