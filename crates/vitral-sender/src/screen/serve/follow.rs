// SPDX-License-Identifier: AGPL-3.0-only
//! The receiver's video layer, kept warm over the whole output and shown
//! only while something moves ([`crate::video`]).

use std::collections::HashSet;
use std::time::{Duration, Instant};

use vitral_proto::Rect;

use super::why_exact::Place;
use super::{Changed, Connected, Latest, Moving, VideoSettings};
use crate::motion::TILE;
use crate::windows_map::Verdict;
use crate::Result;

/// Minimum tiles withheld from video by `windows_map` (e.g. a desktop
/// selection rectangle on `Progman` or bare GNOME desktop) to send non-video
/// changes as atomic whole frames instead of torn horizontal bands.
const EXACT_WHOLE_TILES: usize = 8;
/// Large withheld desktop/shell change (e.g. full `Progman` clear or maximize
/// backdrop) that enters whole-frame mode even if a prior change was banding.
const EXACT_WHOLE_LARGE: usize = 400;
/// How long atomic whole-frame mode stays active after the last withheld
/// desktop/shell change so releases and brief drag pauses also go whole.
const EXACT_WHOLE_FOR: Duration = Duration::from_millis(600);

/// Tracks ongoing exact-only desktop/shell changes withheld from video so
/// `serve` sends them atomically through [`super::pace::Pace::set_whole`].
#[derive(Debug, Default)]
pub(super) struct ExactWhole {
    until: Option<Instant>,
    banding: bool,
}

impl ExactWhole {
    /// True while non-video desktop/shell changes should go as whole frames.
    pub(super) fn active(&self, showing_video: bool, now: Instant) -> bool {
        !showing_video && self.until.is_some_and(|until| now < until)
    }

    /// Updates whole-frame mode from the tiles kept for video vs withheld by
    /// `windows_map` in the current look.
    pub(super) fn look(&mut self, showing_video: bool, kept: usize, withheld: usize, now: Instant) {
        if showing_video {
            self.until = None;
            return;
        }
        if kept > 0 {
            return;
        }
        let active = self.until.is_some_and(|until| now < until);
        if (active && withheld > 0)
            || (!self.banding && withheld >= EXACT_WHOLE_TILES)
            || withheld >= EXACT_WHOLE_LARGE
        {
            self.until = Some(now + EXACT_WHOLE_FOR);
        }
    }

    /// Records whether a non-whole frame left bands waiting for later frames.
    pub(super) fn after_frame(&mut self, whole: bool, all_sent: bool) {
        self.banding = !whole && !all_sent;
    }
}

/// Keeps the receiver's video layer over the whole output, shown while
/// something is `moving`; what a layer that ended or hid covered is sent
/// again losslessly.
pub(super) fn follow_video(
    c: &mut Connected,
    latest: &Latest,
    moving: Moving,
    settings: VideoSettings,
) -> Result<()> {
    if c.size.is_none() || !c.first.pixels_sent {
        return Ok(());
    }
    // A video layer over the whole output, its encoder started as soon as
    // the receiver comes and kept awake, encoding what changes even while
    // hidden: hidden while nothing moves, shown at once when something does
    // (`rest`). It covers all of the screen ([`crate::motion::video_cover`]).
    let wanted = c.size.map(|(w, h)| crate::motion::video_cover(w, h));
    // What the layer gives back to send exactly, on the screen.
    let screen = c.size.map(|(w, h)| Rect::new(0, 0, w, h));
    let on_screen = |r: Rect| screen.and_then(|s| crate::motion::intersection(r, s));
    // The video's bit rate follows the link, and, on a link split in
    // screens, this screen's share of it ([`crate::rate::Shared`]).
    let (scale, share) = (c.receiver.bitrate_scale(), c.receiver.link_share());
    let output = c.receiver.output();
    let engine = &mut c.receiver.engine;
    let ended = c
        .video
        .follow_shared(engine, output, wanted, settings, scale, share)?;
    // A large change that flow control held past its burst still shows a
    // steady layer ([`crate::video::ReceiverVideo::missed_burst`]).
    let mut moving = moving;
    if settings.steady && !moving.starts && !moving.hold_exact {
        moving.starts = c
            .video
            .missed_burst(|since, origin| latest.tiles_since(since, origin));
    }
    if let Some(ended) = ended.and_then(on_screen) {
        c.unsent = c.unsent.and(Changed::Area(ended));
        c.waiting_since = c.waiting_since.or(Some(Instant::now()));
    }
    // A still screen shows exactly, below the hidden layer.
    if let Some(still) = c
        .video
        .rest(&mut c.receiver.engine, Instant::now(), moving)?
        .and_then(on_screen)
    {
        c.unsent = c.unsent.and(Changed::Area(still));
        c.waiting_since = c.waiting_since.or(Some(Instant::now()));
    }
    // For a receiver that takes masks, the layer shows only in the tiles
    // that move; those that stopped go back to exact, a few a frame.
    let size = c.size.unwrap_or_default();
    let has_unsent = c.unsent != Changed::Nothing;
    // Where the windows are listed, only theirs show ([`crate::windows_map`]).
    let (now, drag) = (Instant::now(), latest.dragging());
    let can_play = c.video.can_play(&c.receiver.engine, settings);
    let mut windows =
        crate::windows_map::Hook::begin(&mut c.aware, &mut c.video, latest, size, now);
    let mut touched = Vec::new();
    let (mut kept_count, mut withheld_count) = (0usize, 0usize);
    c.video.lost_looks(|since| latest.tiles_lost(since));
    let exact = c.video.follow_tiles(
        &mut c.receiver.engine,
        size,
        (has_unsent, drag),
        |since, origin| {
            let tiles = latest.tiles_since(since, origin);
            touched.clone_from(&tiles.0);
            let (kept, eager, at) = windows.touched(tiles, drag, now);
            // What the windows kept out of the video.
            let may = kept.iter().copied().collect::<HashSet<_>>();
            let withheld: Vec<_> = touched
                .iter()
                .copied()
                .filter(|t| !may.contains(t))
                .collect();
            kept_count = kept.len();
            withheld_count = withheld.len();
            (kept, withheld, eager, at)
        },
        now,
    )?;
    let verdict = windows.verdict().unwrap_or_default();
    windows.end(&mut c.video);
    c.exact_whole
        .look(c.video.showing(), kept_count, withheld_count, now);
    for r in exact.into_iter().filter_map(on_screen) {
        c.unsent = c.unsent.and(Changed::Area(r));
        c.waiting_since = c.waiting_since.or(Some(Instant::now()));
    }
    if can_play {
        say_why_exact(c, latest, (&touched, size), &verdict, now);
    }
    Ok(())
}

/// Says in the log which rule kept a large change of the `touched` tiles of
/// a screen of `size` exact ([`why_exact`]): the motion's, while the layer
/// rests hidden ([`Latest::why_no_start`]); the windows', in their
/// `verdict`; or else the layer's tiles' own.
fn say_why_exact(
    c: &mut Connected,
    latest: &Latest,
    (touched, size): (&[(u32, u32)], (u32, u32)),
    verdict: &Verdict,
    now: Instant,
) {
    let total = (size.0.div_ceil(TILE) * size.1.div_ceil(TILE)) as usize;
    let exact = !c.video.shows_any_of(touched);
    let place = Place {
        window: verdict.window,
        class: verdict.class.as_deref(),
    };
    let video = &c.video;
    let line = c
        .why_exact
        .look(now, (touched.len(), total), exact, place, || {
            match (video.hidden_why(), &verdict.why) {
                (Some("hidden"), None) => latest.why_no_start(now),
                (Some("hidden"), Some(windows)) => {
                    format!("{}; then {windows}", latest.why_no_start(now))
                }
                (Some(why), _) => why.into(),
                (None, Some(windows)) => windows.clone(),
                (None, None) => "the tiles' own rules: a small or thin change, or tiles \
                                 that went back to exact just now"
                    .into(),
            }
        });
    if let Some(line) = line {
        eprintln!("{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_selection_withheld_from_video_uses_atomic_whole_frames() {
        let t0 = Instant::now();
        let mut ew = ExactWhole::default();
        assert!(!ew.active(false, t0));
        // Tiny taskbar clock tick (< 8 tiles) does not switch modes.
        ew.look(false, 0, 4, t0);
        assert!(!ew.active(false, t0));
        // Desktop selection box on Progman (16..678 tiles withheld, 0 kept)
        // immediately enables whole-frame mode and stays active through slow moves.
        ew.look(false, 0, 20, t0);
        assert!(ew.active(false, t0));
        let t1 = t0 + Duration::from_millis(400);
        ew.look(false, 0, 3, t1);
        assert!(ew.active(false, t1 + Duration::from_millis(500)));
        // Expires cleanly after quiet period, then re-activates on box release.
        let t2 = t1 + EXACT_WHOLE_FOR + Duration::from_millis(1);
        assert!(!ew.active(false, t2));
        ew.look(false, 0, 678, t2);
        assert!(ew.active(false, t2));
        // Active video clears whole-frame mode so refills stay bounded.
        ew.look(true, 0, 100, t2);
        assert!(!ew.active(true, t2));
        assert!(!ew.active(false, t2));
    }

    #[test]
    fn withheld_strip_does_not_hijack_a_large_page_already_banding() {
        let t0 = Instant::now();
        let mut ew = ExactWhole::default();
        // A normal window changed (kept > 0) and left bands waiting.
        ew.look(false, 500, 0, t0);
        ew.after_frame(false, false);
        assert!(!ew.active(false, t0));
        // Taskbar strip changes while the page is still banding: stay banded
        // so `pace/ahead` sends the strip ahead of the page.
        ew.look(false, 0, 240, t0 + Duration::from_millis(33));
        assert!(!ew.active(false, t0 + Duration::from_millis(33)));
        // Once banding finishes, a subsequent desktop drag goes whole again.
        ew.after_frame(false, true);
        ew.look(false, 0, 60, t0 + Duration::from_millis(200));
        assert!(ew.active(false, t0 + Duration::from_millis(200)));
    }

    #[test]
    fn full_desktop_change_enters_whole_mode_even_after_banding() {
        let t0 = Instant::now();
        let mut ew = ExactWhole::default();
        ew.after_frame(false, false);
        // Full Progman backdrop (4000 tiles) overrides prior banding.
        ew.look(false, 0, 4000, t0);
        assert!(ew.active(false, t0));
    }
}
