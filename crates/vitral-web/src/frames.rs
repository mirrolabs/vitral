// SPDX-License-Identifier: AGPL-3.0-only
//! The frames given to a video layer's decoder, numbered, so that a picture
//! is known by the frame it was decoded from.
//!
//! A decoder hands pictures over later than it is given their frames, and
//! some hold one frame back until the next is given. The page must not take
//! the picture of frame N-1 for that of frame N: the exact pixels of frame
//! N would show beside an older picture, and a tile that frame N's mask
//! added would open on it ([`crate::framed_mask::Need`]).

use std::collections::VecDeque;

use crate::framed_mask::Need;

/// The most frames given whose numbers are kept: a decoder never holds more
/// than a few (`www/video.js` skips frames past `MOST_QUEUED`).
const KEPT: usize = 32;

/// How far a picture's timestamp may be from its frame's: less than half
/// the distance between two frames' timestamps, which is one.
const ROUNDED: f64 = 0.25;

/// The frames of one video layer.
#[derive(Debug, Default)]
pub(crate) struct Frames {
    /// How many frames the decoder took: the index of the next.
    pub(crate) next: u64,
    /// The timestamp and index of each frame given and not handed back.
    given: VecDeque<(f64, u64)>,
    /// The index of the frame the picture on screen was decoded from.
    pub(crate) on_screen: Option<u64>,
    /// The index of the last picture handed back.
    last_out: Option<u64>,
    /// The frame each tile's picture must come from at least.
    pub(crate) need: Need,
}

impl Frames {
    /// The decoder took a frame under `timestamp`. Returns the frame's
    /// index, and how many frames given before it the decoder had not
    /// handed back yet.
    pub(crate) fn gave(&mut self, timestamp: f64) -> (u64, u32) {
        let inside = self.given.len() as u32;
        if self.given.len() >= KEPT {
            self.given.pop_front();
        }
        let index = self.next;
        self.given.push_back((timestamp, index));
        self.next += 1;
        (index, inside)
    }

    /// The index of the frame a picture handed back under `timestamp` was
    /// decoded from; the frames given before it count as handed back too.
    ///
    /// Without a timestamp, the oldest frame not handed back: pictures come
    /// in the order of their frames. Timestamps are whole numbers one apart
    /// (`www/video.js` counts the frames), so one that a decoder rounded
    /// still names its frame within [`ROUNDED`]. A wider margin took the
    /// picture of frame N-1 for that of frame N whenever frame N was
    /// already given, as with a decoder that holds a frame back.
    pub(crate) fn out(&mut self, timestamp: Option<f64>) -> u64 {
        let mut index = None;
        match timestamp {
            Some(t) => {
                while self
                    .given
                    .front()
                    .is_some_and(|&(given, _)| given <= t + ROUNDED)
                {
                    index = self.given.pop_front().map(|(_, i)| i);
                }
            }
            None => index = self.given.pop_front().map(|(_, i)| i),
        }
        let index = index.or(self.last_out).unwrap_or(0);
        self.last_out = Some(index);
        index
    }

    /// How many frames the decoder has not handed back.
    pub(crate) fn inside(&self) -> usize {
        self.given.len()
    }

    /// True if frame `index` is the only one the decoder has not handed
    /// back: given long ago, the decoder holds it until the next is given.
    pub(crate) fn alone_inside(&self, index: u64) -> bool {
        self.given.len() == 1 && self.given.front().is_some_and(|&(_, i)| i == index)
    }

    /// The layer hid: the picture on screen is older than the exact pixels
    /// that show below it meanwhile.
    pub(crate) fn hid(&mut self) {
        self.need.hide(self.next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_known_by_the_frame_it_was_decoded_from() {
        let mut f = Frames::default();
        assert_eq!(f.gave(0.0), (0, 0));
        assert_eq!(f.gave(1.0), (1, 1));
        // A decoder that holds a frame back hands over frame 0's picture
        // once given frame 1: not frame 1's.
        assert_eq!(f.out(Some(0.0)), 0);
        assert!(f.alone_inside(1));
        assert_eq!(f.gave(2.0), (2, 1));
        assert!(!f.alone_inside(1));
        // A picture skipped: the frames before the one handed back are out.
        assert_eq!(f.out(Some(2.0)), 2);
        assert_eq!(f.gave(3.0), (3, 0));
        // A timestamp a decoder rounded, one of no frame inside, and none.
        assert_eq!(f.gave(4.0), (4, 1));
        assert_eq!(f.out(Some(2.9999)), 3);
        assert_eq!(f.out(Some(3.2)), 3, "frame 4 is still inside");
        assert_eq!(f.out(Some(4.0001)), 4);
        assert_eq!(f.gave(5.0), (5, 0));
        assert_eq!(f.out(None), 5);
        assert_eq!(f.gave(6.0), (6, 0));
        assert_eq!(f.out(None), 6);
        assert_eq!(f.out(None), 6, "nothing inside: the last one again");
    }
}
