// SPDX-License-Identifier: AGPL-3.0-only
//! The playout queue of a film: which of the messages received and not
//! applied yet may be applied now ([`Queue`]).
//!
//! In film mode ([`crate::film`]) every frame is due at a time of its own.
//! The link side still applies the messages in the order they came, each
//! frame whole, and hands the page each frame's exact pixels with its
//! decoded picture, as outside film mode: the page shows the same pictures
//! in the same order, only later. So nothing that holds without the queue
//! is lost with it: no tile opens on an older picture, and no exact pixels
//! show beside a picture of another frame. Exact updates outside the video
//! wait with the frames around them rather than go ahead: going ahead, a
//! window drawn exactly would move over a video that has not moved yet.
//!
//! What waits is the coded frames, a few kilobytes each. Their decoded
//! pictures are a decoder's own buffers, of which it has few: the decoder
//! is given a frame only shortly before the frame is due.
//!
//! The queue numbers the messages as they arrive and keeps, for each
//! `Commit` that has a due time, its number and that time. A message may be
//! applied once the first such `Commit` at or after it is due, and at once
//! if there is none. A frame without a due time, received before film mode
//! began, thus waits behind no frame but may wait with the first frame of
//! the film, whose delay is still close to zero.

use std::collections::VecDeque;

/// Times closer than this to now count as now, in milliseconds: a timer of
/// the browser is no finer.
const NOW_MS: f64 = 0.5;

/// The due times of the frames received and not applied yet.
#[derive(Debug, Default)]
pub struct Queue {
    /// How many messages arrived, and how many were applied.
    arrived: u64,
    applied: u64,
    /// The number of each `Commit` that has a due time, and that time.
    dues: VecDeque<(u64, f64)>,
}

impl Queue {
    /// A message arrived. Returns its number.
    pub fn queued(&mut self) -> u64 {
        self.arrived += 1;
        self.arrived - 1
    }

    /// The message that arrived last is a `Commit`, due at `due`.
    pub fn commit(&mut self, due: f64) {
        self.dues.push_back((self.arrived.saturating_sub(1), due));
    }

    /// The number of the oldest message not applied yet.
    pub fn next(&self) -> u64 {
        self.applied
    }

    /// The oldest message was applied.
    pub fn applied(&mut self) {
        self.applied += 1;
        while self.dues.front().is_some_and(|&(n, _)| n < self.applied) {
            self.dues.pop_front();
        }
    }

    /// How long from `now` the oldest message waits, in milliseconds;
    /// `None` if it may be applied now.
    pub fn wait(&self, now: f64) -> Option<f64> {
        let &(_, due) = self.dues.front()?;
        (due - now > NOW_MS).then_some(due - now)
    }

    /// When message `number` may be applied; `None` if no `Commit` at or
    /// after it has a due time.
    pub fn due(&self, number: u64) -> Option<f64> {
        let at = self.dues.partition_point(|&(n, _)| n < number);
        self.dues.get(at).map(|&(_, due)| due)
    }

    /// How long ago the oldest frame was due at `now`, in milliseconds:
    /// above zero, the link side applies frames later than they are due.
    pub fn late_by(&self, now: f64) -> f64 {
        self.dues.front().map_or(0.0, |&(_, due)| now - due)
    }

    /// How many frames wait for their time.
    pub fn frames(&self) -> usize {
        self.dues.len()
    }

    /// Film mode ended: every message may be applied now.
    pub fn release(&mut self) {
        self.dues.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Queues a frame of `messages` messages, the last its `Commit`.
    fn frame(q: &mut Queue, messages: u32, due: Option<f64>) {
        for _ in 0..messages {
            q.queued();
        }
        if let Some(due) = due {
            q.commit(due);
        }
    }

    #[test]
    fn a_frame_is_applied_whole_once_it_is_due() {
        let mut q = Queue::default();
        assert_eq!(q.wait(0.0), None);
        frame(&mut q, 3, Some(100.0));
        frame(&mut q, 2, Some(133.0));
        assert_eq!((q.frames(), q.next()), (2, 0));
        assert_eq!(q.wait(40.0), Some(60.0));
        assert_eq!(q.wait(99.8), None, "as good as now");
        // Its three messages go together; the next frame waits.
        for _ in 0..3 {
            assert_eq!(q.wait(100.0), None);
            q.applied();
        }
        assert_eq!(q.wait(100.0), Some(33.0));
        assert_eq!((q.frames(), q.next()), (1, 3));
    }

    #[test]
    fn a_burst_plays_out_frame_by_frame() {
        // Three frames that arrived together, due 33 ms apart.
        let mut q = Queue::default();
        for i in 0..3 {
            frame(&mut q, 2, Some(100.0 + 33.0 * f64::from(i)));
        }
        let mut applied = Vec::new();
        for now in [100.0, 110.0, 133.0, 150.0, 166.0] {
            while q.next() < 6 && q.wait(now).is_none() {
                q.applied();
                applied.push((q.next(), now));
            }
        }
        let at: Vec<f64> = applied.iter().map(|&(_, now)| now).collect();
        assert_eq!(at, [100.0, 100.0, 133.0, 133.0, 166.0, 166.0]);
    }

    #[test]
    fn messages_after_the_last_due_time_do_not_wait() {
        let mut q = Queue::default();
        // A frame from before film mode, then one in it, then messages
        // whose `Commit` has not arrived.
        frame(&mut q, 2, None);
        frame(&mut q, 2, Some(50.0));
        frame(&mut q, 1, None);
        assert_eq!(q.due(0), Some(50.0), "with the first frame of the film");
        assert_eq!(q.due(3), Some(50.0));
        assert_eq!(q.due(4), None);
        for _ in 0..4 {
            q.applied();
        }
        assert_eq!(q.wait(0.0), None);
    }

    #[test]
    fn a_film_that_ends_releases_every_frame() {
        let mut q = Queue::default();
        frame(&mut q, 2, Some(100.0));
        frame(&mut q, 2, Some(133.0));
        assert_eq!(q.late_by(120.0), 20.0);
        q.release();
        assert_eq!((q.wait(0.0), q.frames(), q.late_by(120.0)), (None, 0, 0.0));
        // Numbers go on: what arrives next is told apart from what waited.
        assert_eq!(q.queued(), 4);
        q.commit(200.0);
        assert_eq!(q.due(1), Some(200.0));
    }
}
