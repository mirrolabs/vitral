// SPDX-License-Identifier: AGPL-3.0-only
//! Keeping the link side ahead of the page and of the video decoders,
//! without ever holding the link: what the link side hands the page to draw
//! and has not been drawn yet, and how the link fares, said to the sender.
//!
//! A tablet's link stopped under a full-screen video (2560x1600, 35 a
//! second): the frame rate fell from 34 to 4, then 0, and the link was let
//! go though QUIC was healthy. The link side handed the page every change
//! and every decoded picture as it came, whether or not the page had drawn
//! the last: a page slower than the link queued 16 MB pictures and decoded
//! video pictures without end, and the pictures it held were the
//! decoder's own buffers, which a hardware decoder has few of, so the
//! decoder stopped too. Now:
//!
//! - changes wait in the receiver core, merged, while the page has about a
//!   screen's pixels still to draw ([`Pace::may_draw`]): they go once it
//!   has drawn them (`crate::bridge::DRAWN`);
//! - a video's decoded picture waits while the page has not shown the last
//!   one (`crate::bridge::VIDEO_SHOWN`, which the page sends once it
//!   presented the picture), in place of any that waited before it, which
//!   is closed unseen: at most two of a decoder's pictures are held at a
//!   time, and in film mode those of the few frames given to the decoder
//!   ahead of their time (`crate::video`). The frames that follow a picture that waits are applied only
//!   once it went, or after a moment ([`crate::page_wait`]), so that a
//!   page that keeps up shows every picture;
//! - the link is read, and frames acknowledged, whatever the page does.
//!
//! What it did is said in the sender's log every [`NOTE_MS`] when it held
//! anything back ([`Pace::note`]), and when the link is opened again.

// Used by the link, which only a browser builds.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::collections::BTreeMap;

/// How often what was held back is said, in milliseconds.
pub const NOTE_MS: f64 = 10_000.0;
/// Waits for video pictures shorter than this in a period are not said.
const WAITED_QUIETLY_MS: f64 = 500.0;

/// What the page has still to draw, and what the link side held back.
#[derive(Debug, Default)]
pub struct Pace {
    /// Pixels handed to the page and not drawn yet.
    in_page: u64,
    /// Decoded pictures handed to the page and not shown yet, by layer.
    videos: BTreeMap<u32, u32>,
    /// Since the period began: draws held back, merged with later ones;
    /// video pictures closed unseen while the page was behind; times a
    /// decoder fell behind; the most frames a decoder had waiting.
    merged: u32,
    dropped: u32,
    behind: u32,
    queue: u32,
    /// The fewest frames a decoder had not handed back when it was given
    /// the next, in the period: more than none, it holds frames back.
    depth: Option<u32>,
    /// Since when the link side waits for a video picture, if it does, and
    /// how long it waited in the period, and since the link began.
    waiting_since: Option<f64>,
    waited: f64,
    waited_all: f64,
    /// When the period began, once it did.
    since: Option<f64>,
    /// Since the link side began: decoded pictures that went to the page,
    /// and those closed unseen.
    posted_all: u64,
    dropped_all: u64,
}

/// What the link side holds back now and held back since it began, for
/// tests and the sender's log ([`Pace::state`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct State {
    pub in_page: u64,
    pub waiting: bool,
    pub waited_ms: f64,
    pub queue: u32,
    pub behind: u32,
    /// Decoded pictures that went to the page, and those closed unseen.
    pub pictures: u64,
    pub dropped: u64,
}

impl Pace {
    /// Whether changes may go to the page now, for an output of
    /// `screen_pixels`: not while it has about a screen still to draw.
    pub fn may_draw(&mut self, screen_pixels: u64) -> bool {
        let may = self.in_page < screen_pixels.max(1);
        if !may {
            self.merged += 1;
        }
        may
    }

    /// `pixels` went to the page to draw.
    pub fn posted(&mut self, pixels: u64) {
        self.in_page += pixels;
    }

    /// The page drew `pixels`; true if changes may have waited for it.
    pub fn drawn(&mut self, pixels: u64) {
        self.in_page = self.in_page.saturating_sub(pixels);
    }

    /// Whether a decoded picture of `layer` may go to the page now: not
    /// while the last one is not shown.
    pub fn video_may_go(&self, layer: u32) -> bool {
        self.videos.get(&layer).copied().unwrap_or(0) == 0
    }

    /// A decoded picture of `layer` went to the page.
    pub fn video_posted(&mut self, layer: u32) {
        *self.videos.entry(layer).or_default() += 1;
        self.posted_all += 1;
    }

    /// The page showed a picture of `layer`.
    pub fn video_shown(&mut self, layer: u32) {
        if let Some(n) = self.videos.get_mut(&layer) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                self.videos.remove(&layer);
            }
        }
    }

    /// A decoded picture was closed unseen, a newer one waiting in its place.
    pub fn dropped(&mut self) {
        self.dropped += 1;
        self.dropped_all += 1;
    }

    /// A decoder fell behind, with `queue` frames waiting in it.
    pub fn behind(&mut self, queue: u32) {
        self.behind += 1;
        self.queue(queue);
    }

    /// A decoder has `queue` frames waiting.
    pub fn queue(&mut self, queue: u32) {
        self.queue = self.queue.max(queue);
    }

    /// A decoder was given a frame while it had not handed back the pictures
    /// of `inside` frames given before.
    pub fn depth(&mut self, inside: u32) {
        self.depth = Some(self.depth.map_or(inside, |d| d.min(inside)));
    }

    /// The link side began to wait for a video picture at `now`.
    pub fn wait_began(&mut self, now: f64) {
        self.waiting_since.get_or_insert(now);
    }

    /// It stopped waiting at `now`.
    pub fn wait_ended(&mut self, now: f64) {
        if let Some(since) = self.waiting_since.take() {
            let waited = (now - since).max(0.0);
            self.waited += waited;
            self.waited_all += waited;
        }
    }

    /// Clears in-flight draw and video-show credits when a link is replaced or
    /// a new session begins so stale credits from a dropped link cannot stall
    /// drawing.
    pub fn reset_inflight(&mut self) {
        self.in_page = 0;
        self.videos.clear();
        self.waiting_since = None;
    }

    /// What it holds back at `now`.
    pub fn state(&self, now: f64) -> State {
        let waiting = self.waiting_since.map_or(0.0, |s| (now - s).max(0.0));
        State {
            in_page: self.in_page,
            waiting: self.waiting_since.is_some(),
            waited_ms: self.waited_all + waiting,
            queue: self.queue,
            behind: self.behind,
            pictures: self.posted_all,
            dropped: self.dropped_all,
        }
    }

    /// Every [`NOTE_MS`], at `now`, what the link side held back in the
    /// period, if anything; `reads` says how the link was read.
    pub fn note(&mut self, now: f64, reads: &str) -> Option<String> {
        let since = *self.since.get_or_insert(now);
        if now - since < NOTE_MS {
            return None;
        }
        let waiting = self.waiting_since.map_or(0.0, |s| (now - s).max(0.0));
        let waited = self.waited + waiting;
        let depth = self.depth.take().unwrap_or(0);
        let said = self.merged > 0
            || self.dropped > 0
            || self.behind > 0
            || depth > 0
            || waited >= WAITED_QUIETLY_MS;
        let line = said.then(|| {
            format!(
                "vitral: in {:.0} s, {reads}; waited {:.1} s for video pictures; a decoder \
                 had up to {} frames waiting, held back {depth} at least and fell behind {} \
                 times; {} draws merged and {} video pictures dropped while the page drew",
                (now - since) / 1000.0,
                waited / 1000.0,
                self.queue,
                self.behind,
                self.merged,
                self.dropped,
            )
        });
        self.since = Some(now);
        self.waited = -waiting;
        self.merged = 0;
        self.dropped = 0;
        self.behind = 0;
        self.queue = 0;
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_decoder_that_holds_frames_back_is_said() {
        let mut p = Pace::default();
        assert!(p.note(0.0, "reads").is_none());
        // Given each frame while the one before was still inside it.
        for inside in [1, 2, 1, 1] {
            p.depth(inside);
        }
        let line = p.note(NOTE_MS, "reads").expect("said");
        assert!(line.contains("held back 1 at least"), "{line}");
        // A decoder that handed everything back once holds nothing.
        p.depth(1);
        p.depth(0);
        assert!(p.note(2.0 * NOTE_MS, "reads").is_none());
    }

    const SCREEN: u64 = 2560 * 1600;

    #[test]
    fn changes_wait_while_the_page_has_a_screen_to_draw() {
        let mut pace = Pace::default();
        assert!(pace.may_draw(SCREEN));
        pace.posted(SCREEN);
        // The page has not drawn the first picture: what follows waits.
        assert!(!pace.may_draw(SCREEN));
        assert!(!pace.may_draw(SCREEN));
        pace.drawn(SCREEN / 2);
        assert!(pace.may_draw(SCREEN));
        pace.posted(1000);
        pace.drawn(SCREEN);
        pace.drawn(SCREEN);
        assert_eq!(pace.state(0.0).in_page, 0);
        assert_eq!(pace.note(1.0, "x"), None);
        let note = pace.note(1.0 + NOTE_MS, "300 records read").unwrap();
        assert!(note.contains("2 draws merged"), "{note}");
        assert!(note.contains("300 records read"), "{note}");
        // Nothing held back since: nothing said.
        assert_eq!(pace.note(1.0 + 2.0 * NOTE_MS, "x"), None);
    }

    #[test]
    fn one_video_picture_at_a_time_goes_to_the_page() {
        let mut pace = Pace::default();
        assert!(pace.video_may_go(7));
        pace.video_posted(7);
        assert!(!pace.video_may_go(7));
        assert!(pace.video_may_go(8));
        pace.video_shown(7);
        assert!(pace.video_may_go(7));
        // An answer from an earlier link counts for nothing.
        pace.video_shown(7);
        pace.video_posted(7);
        assert!(!pace.video_may_go(7));
        // What went and what was closed unseen is counted for the tests.
        pace.dropped();
        let state = pace.state(0.0);
        assert_eq!((state.pictures, state.dropped), (2, 1));
    }

    #[test]
    fn waits_for_pictures_are_counted() {
        let mut pace = Pace::default();
        pace.note(0.0, "");
        pace.wait_began(100.0);
        pace.wait_began(200.0);
        assert!(pace.state(400.0).waiting);
        assert_eq!(pace.state(400.0).waited_ms, 300.0);
        pace.wait_ended(500.0);
        pace.wait_began(1000.0);
        pace.behind(9);
        pace.queue(3);
        let state = pace.state(1200.0);
        assert_eq!((state.waited_ms, state.queue, state.behind), (600.0, 9, 1));
        // The wait under way when the period ends counts in both periods'
        // share only once.
        let note = pace.note(NOTE_MS, "r").unwrap();
        assert!(note.contains("waited 9.4 s"), "{note}");
        assert!(note.contains("up to 9 frames waiting, held back 0 at least and fell behind 1"));
        pace.wait_ended(NOTE_MS + 600.0);
        let note = pace.note(2.0 * NOTE_MS, "r").unwrap();
        assert!(note.contains("waited 0.6 s"), "{note}");
    }

    #[test]
    fn reset_inflight_clears_stale_page_and_video_credits() {
        let mut pace = Pace::default();
        pace.posted(SCREEN);
        pace.video_posted(7);
        pace.wait_began(100.0);
        assert!(!pace.may_draw(SCREEN));
        assert!(!pace.video_may_go(7));
        assert!(pace.state(200.0).waiting);

        pace.reset_inflight();
        assert!(pace.may_draw(SCREEN));
        assert!(pace.video_may_go(7));
        assert!(!pace.state(300.0).waiting);
        assert_eq!(pace.state(300.0).in_page, 0);
    }
}
