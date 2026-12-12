// SPDX-License-Identifier: AGPL-3.0-only
//! Decides whether sustained motion plays on a screen, from the pictures
//! recorded for it (docs/video.md, "Finding motion").
//!
//! Each picture is summarized only by how many 32-pixel tiles changed across
//! the screen and whether those changes span a video-sized 2D band; no
//! per-tile change frequency map is kept and no sub-rectangles are combined or
//! cropped. The video layer always covers the whole screen ([`video_cover`]),
//! masked to moving tiles by `crate::video`.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use vitral_proto::Rect;

/// Side of a tile, in pixels.
pub(crate) const TILE: u32 = 32;
/// How far back pictures are counted.
const WINDOW: Duration = Duration::from_secs(1);
/// Pictures within [`WINDOW`] with a video-sized change: below this rate,
/// changes are intermittent, not played. Reached within half a second of a 24
/// to 30 frames a second video, so that it goes as video almost at once.
const MIN_PICTURES: usize = 12;
/// How long sustained motion must be seen before it counts as playing;
/// seeing it at all already takes [`MIN_PICTURES`] pictures.
const CONFIRM: Duration = Duration::from_millis(400);
/// Sustained motion starts only while pictures keep arriving: a page flicked
/// and then still is not a video, however fast it changed.
const STILL_CHANGING: Duration = Duration::from_millis(200);
/// While windows move, and this long after, sustained motion is not started:
/// a window dragged changes much of the screen in every picture, which layer
/// copies send for a few bytes.
const REARRANGING: Duration = Duration::from_millis(700);
/// While content scrolls, and this long after (a page flicked goes on).
const SCROLLING: Duration = Duration::from_millis(1500);
/// How long sustained motion outlives its last active picture while all else
/// is still.
const GRACE: Duration = Duration::from_millis(1500);
/// How long sustained motion outlives its last active picture while small
/// unrelated pictures keep arriving elsewhere on the screen.
const ACTIVE_IDLE: Duration = Duration::from_millis(500);
/// Minimum changed tile columns in a 32-pixel horizontal band (~192 px) and
/// minimum such bands in a single picture (~160 px) for a change to count as
/// a 2D video-sized block rather than a thin border or toolbar.
const MIN_BAND_TILES: u32 = 6;
const MIN_BANDS: u32 = 5;
/// Minimum changed tiles in a single picture for normal sustained video
/// (about 256 by 192 pixels).
const MIN_VIDEO_TILES: usize = 48;
/// Minimum changed tiles in a picture to keep an already-playing video alive
/// during calm scenes.
const MIN_KEEP_TILES: usize = 16;

/// Summary of one recorded picture.
#[derive(Clone, Copy)]
struct Picture {
    at: Instant,
    /// Number of 32-pixel tiles whose rows changed in this picture.
    tiles: usize,
    /// True if this picture had a video-sized 2D block of changed tiles.
    video_sized: bool,
    /// True if this picture had a smaller 2D moving block, used while the link
    /// is pressed ([`pressed`]).
    pressed_sized: bool,
}

/// Whole-screen motion state of one monitor, as its pictures arrive.
pub struct Motion {
    width: u32,
    height: u32,
    columns: u32,
    rows: u32,
    /// Reusable per-band column hit counters (zero per-frame allocations).
    row_hits: Vec<u8>,
    /// Summaries of pictures within [`WINDOW`].
    pictures: VecDeque<Picture>,
    /// Since when sustained motion has been seen in [`WINDOW`].
    seen_since: Option<Instant>,
    /// When the last active picture arrived while sustained motion is playing.
    playing: Option<Instant>,
    /// Until when what changes is no video: windows moved, content scrolled.
    quiet_until: Option<Instant>,
    /// The link cannot carry what changes exactly ([`pressed`]).
    pressed: bool,
    /// Until when windows move: no video even while pressed.
    windows_until: Option<Instant>,
    /// Until when what changes is expected to move: after a click or tap.
    expected_until: Option<Instant>,
    /// The screen is steady ([`steady`]): when sustained motion last
    /// started, and last stopped.
    steady: bool,
    /// The video shows only inside the window that moves ([`confined`]).
    confined: bool,
    started: Option<Instant>,
    stopped: Option<Instant>,
}

impl Motion {
    pub fn new(width: u32, height: u32) -> Self {
        let columns = width.div_ceil(TILE);
        let rows = height.div_ceil(TILE);
        Self {
            width,
            height,
            columns,
            rows,
            row_hits: vec![0; columns as usize],
            pictures: VecDeque::new(),
            seen_since: None,
            playing: None,
            quiet_until: None,
            pressed: false,
            windows_until: None,
            expected_until: None,
            steady: false,
            confined: false,
            started: None,
            stopped: None,
        }
    }

    /// A window moved at `at`: what changes then is no video.
    pub fn rearranged(&mut self, at: Instant) {
        self.quiet(at + REARRANGING);
        self.windows_until = Some(at + REARRANGING);
    }

    /// Content scrolled at `at`, by a receiver's finger or wheel or as the
    /// engine found: what changes then is no video either.
    pub fn scrolled(&mut self, at: Instant) {
        self.quiet(at + SCROLLING);
    }

    fn quiet(&mut self, until: Instant) {
        self.quiet_until = Some(self.quiet_until.map_or(until, |u| u.max(until)));
    }

    fn rearranging(&self, now: Instant) -> bool {
        self.quiet_until.is_some_and(|until| now < until)
    }

    /// The size of the screen, in pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Takes in a picture that arrived at `at`: `changed[y]` is the first and
    /// last column that changed on row `y`, if any did.
    pub fn picture(&mut self, at: Instant, changed: &[Option<(u32, u32)>]) {
        let max_x = self.width.saturating_sub(1);
        let mut tiles = 0usize;
        let mut video_bands = 0u32;
        let mut pressed_bands = 0u32;
        for rows in changed.chunks(TILE as usize) {
            self.row_hits.fill(0);
            for &(first, last) in rows.iter().flatten() {
                let first = first.min(max_x) / TILE;
                let last = last.min(max_x) / TILE;
                for count in &mut self.row_hits[first as usize..=last as usize] {
                    *count = count.saturating_add(1);
                }
            }
            let min_rows = (rows.len() / 4).max(1) as u8;
            let band_tiles = self.row_hits.iter().filter(|&&c| c >= min_rows).count() as u32;
            tiles += band_tiles as usize;
            if band_tiles >= MIN_BAND_TILES {
                video_bands += 1;
            }
            if band_tiles >= pressed::MIN_BAND_TILES {
                pressed_bands += 1;
            }
        }
        let video_sized = tiles >= MIN_VIDEO_TILES
            && video_bands >= MIN_BANDS
            && (!self.strict() || tiles >= self.starts_least());
        let pressed_sized = tiles >= pressed::MIN_TILES && pressed_bands >= pressed::MIN_BANDS;
        self.pictures.push_back(Picture {
            at,
            tiles,
            video_sized,
            pressed_sized,
        });
        self.update(at);
    }

    /// True if sustained motion plays on the screen at `now`.
    pub fn playing(&mut self, now: Instant) -> bool {
        self.update(now);
        self.playing.is_some()
    }

    /// Forgets pictures older than the window.
    fn forget(&mut self, now: Instant) {
        while let Some(front) = self.pictures.front() {
            if now.saturating_duration_since(front.at) <= WINDOW {
                break;
            }
            self.pictures.pop_front();
        }
    }

    /// Forgets pictures older than the window, and updates whether sustained
    /// motion plays.
    fn update(&mut self, now: Instant) {
        self.forget(now);
        if let Some(last) = self.playing {
            let last_seen = self
                .pictures
                .iter()
                .rev()
                .find(|p| p.tiles >= MIN_KEEP_TILES)
                .map_or(last, |p| p.at.max(last));
            let idle_while_active = self
                .pictures
                .back()
                .is_some_and(|p| p.at.saturating_duration_since(last_seen) >= ACTIVE_IDLE);
            let ends = idle_while_active || now.saturating_duration_since(last_seen) >= GRACE;
            if ends && !self.dwells(now) {
                self.playing = None;
                self.seen_since = None;
                self.stopped = Some(now);
            } else if ends {
                return;
            } else {
                self.playing = Some(last_seen);
                return;
            }
        }
        let changing = self
            .pictures
            .back()
            .is_some_and(|p| now.saturating_duration_since(p.at) <= STILL_CHANGING);
        let video_count = self.pictures.iter().filter(|p| p.video_sized).count();
        let pressed_count = self.pictures.iter().filter(|p| p.pressed_sized).count();
        let video_found = changing && !self.rearranging(now) && video_count >= MIN_PICTURES;
        let pressed_found =
            self.pressed && changing && !self.no_video(now) && pressed_count >= pressed::PICTURES;
        if !video_found && !pressed_found || self.rests(now) {
            self.seen_since = None;
            return;
        }
        let since = *self.seen_since.get_or_insert(now);
        let confirm = if self.pressed {
            pressed::CONFIRM
        } else {
            CONFIRM
        };
        if now.saturating_duration_since(since) >= confirm {
            self.playing = Some(now);
            self.started = Some(now);
        }
    }
}

/// The video layer over a screen of `width` by `height`, from its top left,
/// sized to the next multiples of 16 (the macroblock, the grid hardware
/// decoders pad to) so that it covers all of it; receivers clip the rest,
/// whose pixels repeat the edge ([`crate::screen::Latest::read_padded`]). A
/// layer a few pixels short left a strip that stayed exact: a line.
pub fn video_cover(width: u32, height: u32) -> Rect {
    Rect::new(
        0,
        0,
        width.next_multiple_of(16),
        height.next_multiple_of(16),
    )
}

/// The area `a` and `b` have in common, if any.
pub fn intersection(a: Rect, b: Rect) -> Option<Rect> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.w).min(b.x + b.w);
    let y1 = (a.y + a.h).min(b.y + b.h);
    (x0 < x1 && y0 < y1).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
}

/// `area` without `hole`: at most four rectangles, above, below, left and
/// right of it.
pub fn without(area: Rect, hole: Rect) -> Vec<Rect> {
    let Some(common) = intersection(area, hole) else {
        return vec![area];
    };
    let (right, bottom) = (area.x + area.w, area.y + area.h);
    let (common_right, common_bottom) = (common.x + common.w, common.y + common.h);
    [
        Rect::new(area.x, area.y, area.w, common.y - area.y),
        Rect::new(area.x, common_bottom, area.w, bottom - common_bottom),
        Rect::new(area.x, common.y, common.x - area.x, common.h),
        Rect::new(common_right, common.y, right - common_right, common.h),
    ]
    .into_iter()
    .filter(|r| !r.is_empty())
    .collect()
}

mod pressed;
mod steady;
#[cfg(test)]
mod tests;
mod why;
