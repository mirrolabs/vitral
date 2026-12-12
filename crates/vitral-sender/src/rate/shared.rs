// SPDX-License-Identifier: AGPL-3.0-only
//! One rate for the parts of a link ([`crate::split`]). A receiver of
//! several screens has one link, and each of its screens is a part served by
//! a thread of its own: each part sized its frames from the whole rate, as
//! if it had the link to itself, and two or three screens moving at once
//! overran it.
//!
//! The parts share one [`Rate`], fed by the acknowledgements of all of
//! them, with all the bytes on their way, and each takes a share of it by
//! need: what it sent of late, or, while something waited after its last
//! frame, as much as it may. The rate is shared as water fills vessels
//! (max-min fairness, Bertsekas and Gallager, *Data Networks*, 1987): a
//! part that needs less than an even share, a still screen's empty frames,
//! gets what it needs, and the rest goes evenly to the parts that need
//! more. A part's own share is reckoned as if it needed all it may have:
//! what it may take at once when it starts to change. The same share sets
//! the bit rate of its video ([`crate::video`]). A link of one part takes
//! the whole rate, exactly as before.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::{Rate, Sent};

/// How far back what a part sent tells its need.
const NEED_OVER: Duration = Duration::from_millis(500);

/// One part's use of the link.
#[derive(Debug, Default)]
struct Use {
    /// The frames it sent of late: when, and their bytes.
    sent: VecDeque<(Instant, usize)>,
    /// Whether something waited to go after its last frame.
    waiting: bool,
    /// Its bytes on their way.
    in_flight: usize,
}

impl Use {
    /// The bytes a second this part needs at `now`.
    fn need(&mut self, now: Instant) -> f64 {
        while self
            .sent
            .front()
            .is_some_and(|&(at, _)| now.saturating_duration_since(at) > NEED_OVER)
        {
            self.sent.pop_front();
        }
        if self.waiting {
            return f64::INFINITY;
        }
        let bytes: usize = self.sent.iter().map(|&(_, b)| b).sum();
        bytes as f64 / NEED_OVER.as_secs_f64()
    }
}

/// A link's rate and the use its parts make of it; a part that went has
/// none.
#[derive(Debug, Default)]
struct Link {
    rate: Rate,
    parts: Vec<Option<Use>>,
}

impl Link {
    /// The share of the rate part `part` may take at `now`: 1 alone.
    fn share(&mut self, part: usize, now: Instant) -> f64 {
        if self.parts.iter().flatten().count() <= 1 {
            return 1.0;
        }
        let total = self.rate.bytes_per_second();
        let others: Vec<f64> = self
            .parts
            .iter_mut()
            .enumerate()
            .filter(|&(j, _)| j != part)
            .filter_map(|(_, u)| u.as_mut().map(|u| u.need(now)))
            .collect();
        (level(total, &others) / total).clamp(0.0, 1.0)
    }
}

/// What a part that needs all it may have gets of `total`, beside parts
/// that need `others`: those that need less than an even share of what is
/// left get what they need, the rest is shared evenly.
pub(crate) fn level(total: f64, others: &[f64]) -> f64 {
    let mut needs = others.to_vec();
    needs.sort_by(f64::total_cmp);
    let mut left = total;
    let count = needs.len() + 1;
    for (k, need) in needs.iter().enumerate() {
        let even = left / (count - k) as f64;
        if *need >= even {
            return even;
        }
        left -= need;
    }
    left
}

/// One part's handle on its link's rate: a receiver of one screen is the
/// only part of its link.
#[derive(Debug)]
pub struct Shared {
    link: Arc<Mutex<Link>>,
    part: usize,
}

impl Default for Shared {
    fn default() -> Self {
        let link = Link {
            rate: Rate::default(),
            parts: vec![Some(Use::default())],
        };
        Self {
            link: Arc::new(Mutex::new(link)),
            part: 0,
        }
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        if let Some(part) = self.lock().parts.get_mut(self.part) {
            *part = None;
        }
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Link> {
        self.link.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Another part of the same link.
    pub fn another(&self) -> Self {
        let mut link = self.lock();
        link.parts.push(Some(Use::default()));
        Self {
            link: Arc::clone(&self.link),
            part: link.parts.len() - 1,
        }
    }

    /// The bytes a second the link's frames may carry now, all parts
    /// together.
    pub fn bytes_per_second(&self) -> f64 {
        self.lock().rate.bytes_per_second()
    }

    /// A frame of this part, `bytes` long, went at `now`; `waiting` if
    /// something waited to go after it. `in_flight` is this part's bytes on
    /// their way.
    pub fn sent(&self, now: Instant, bytes: usize, waiting: bool, in_flight: usize) {
        if let Some(Some(part)) = self.lock().parts.get_mut(self.part) {
            part.sent.push_back((now, bytes));
            part.waiting = waiting;
            part.in_flight = in_flight;
        }
    }

    /// A frame of this part was acknowledged ([`Rate::acked`]), with
    /// `in_flight` of this part's bytes still on their way: the link's rate
    /// takes it, with the bytes of every part on their way.
    pub fn acked(&self, now: Instant, trip_us: u64, sent: Sent, fps: u32, in_flight: usize) {
        let mut link = self.lock();
        if let Some(Some(part)) = link.parts.get_mut(self.part) {
            part.in_flight = in_flight;
        }
        let on_way = link.parts.iter().flatten().map(|u| u.in_flight).sum();
        link.rate.acked(now, trip_us, sent, fps, on_way);
    }

    /// The share of the link's rate this part may take at `now`.
    pub fn share(&self, now: Instant) -> f64 {
        self.lock().share(self.part, now)
    }

    /// The bytes this part's next frame may carry, at `fps` frames a
    /// second: its share of the link's frame ([`Rate::frame_budget`]).
    pub fn frame_budget(&self, fps: u32, now: Instant) -> usize {
        let mut link = self.lock();
        let whole = link.rate.frame_budget(fps);
        if link.parts.iter().flatten().count() <= 1 {
            return whole;
        }
        (whole as f64 * link.share(self.part, now)) as usize
    }
}

#[cfg(test)]
mod tests;
