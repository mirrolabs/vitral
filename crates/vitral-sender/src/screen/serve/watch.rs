// SPDX-License-Identifier: AGPL-3.0-only
//! The black box's watch over one device: a few times a second, what the
//! device holds (the engine's mirror of it) is compared with the screen,
//! cell by cell, outside where the video shows. A cell that stays behind
//! the screen longer than [`LATE`] is said in the log, with what the
//! sender was doing about it, and again once the device caught up: a
//! stale edge or corner is found as it happens, not guessed at. Such a
//! cell goes again at once, first in the next frame, ahead of what waits
//! ([`super::pace::Pace::resend`]). Where the
//! video shows over a cell that has stood still for [`LINGERS`], that is
//! said too, and its tiles leave the video, their exact pixels first in the
//! next frame ([`crate::video::ReceiverVideo::release`]): a cell left rough,
//! a line a shade off, an old piece of a page. The tile beside what moves
//! shows the video by design, and is neither said nor taken out.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use vitral_proto::Rect;

use super::{Changed, Connected, Latest, SCREEN_LAYER};
use crate::motion::intersection;
use sum::sum;

mod sum;

/// How often the watch looks while a cell is behind, and the side of a cell.
const EVERY: Duration = Duration::from_millis(250);
/// Wider cadence above 1080 rows (1440p, 2560x1600, 4K) or when nothing is behind,
/// cutting memory bandwidth on the send thread while catching `LATE` promptly.
const EVERY_LARGE: Duration = Duration::from_millis(600);
/// Cadence while video covers the entire screen (no non-video cells to check).
const EVERY_VIDEO: Duration = Duration::from_millis(1_000);
/// Above a phone's 2640 by 1080, whose cells behind are looked at every
/// [`EVERY`] while no video shows.
const LARGE_PIXELS: u64 = 3_000_000;
/// Above 1920 by 1200, a screen is looked at every [`EVERY_LARGE`] while
/// the video shows: a look copies the whole screen and what the device
/// holds, on the thread that sends the video's pictures, and every
/// [`EVERY`] on a phone's 2340 by 1080 it slowed a film down.
const LARGE_PLAYING: u64 = 2_500_000;
const CELL: u32 = 64;
/// How long a cell may stay behind the screen before it is said.
const LATE: Duration = Duration::from_millis(500);
/// How long the video may show over a cell that stands still.
const LINGERS: Duration = Duration::from_secs(2);

/// How many times the user said they saw something wrong ([`mark_seen`]).
static SEEN: AtomicU64 = AtomicU64::new(0);

/// The user saw something wrong on a device: at their next look, the
/// watches of every device say what it lacks of the screen now, however
/// short a time it has.
pub fn mark_seen() {
    SEEN.fetch_add(1, Ordering::Relaxed);
}

/// One device's watch.
#[derive(Default)]
pub(super) struct Watch {
    next: Option<Instant>,
    /// The count of [`SEEN`] this watch last said.
    seen: u64,
    /// Capture picture counter when this watch last verified the screen.
    last_pictures: Option<u64>,
    /// True if any cell was behind or lingering under video on the last look.
    tracking: bool,
    size: (u32, u32),
    /// For each cell: since when it is behind the screen, and whether that
    /// was said.
    behind: Vec<Option<(Instant, bool)>>,
    /// For each cell: the screen's pixels' sum, and since when it has not
    /// changed while the video showed over it; whether that was said.
    still: Vec<(u64, Option<(Instant, bool)>)>,
    /// Reusable per-cell mask of video coverage for O(cells + video_tiles) lookup.
    video_cells: Vec<bool>,
    screen: Vec<u32>,
    mirror: Vec<u32>,
}

/// How long until the next look at a screen of `size`: `tracking` while a
/// cell is behind; `video` says whether the video shows in every cell, or
/// `None` while it shows in none.
fn watch_interval((width, height): (u32, u32), tracking: bool, video: Option<bool>) -> Duration {
    let large = if video.is_some() {
        LARGE_PLAYING
    } else {
        LARGE_PIXELS
    };
    if video == Some(true) && !tracking {
        EVERY_VIDEO
    } else if !tracking || u64::from(width) * u64::from(height) > large {
        EVERY_LARGE
    } else {
        EVERY
    }
}

/// Looks at device `c` when a look is due; says in the log what is late.
pub(super) fn watch(c: &mut Connected, latest: &Latest, program: &str) {
    let now = Instant::now();
    let Some(size) = c.size else {
        return;
    };
    if c.watch.next.is_some_and(|next| now < next) {
        return;
    }
    let seen = SEEN.load(Ordering::Relaxed);
    let pictures = latest.pictures();
    let video = c.video.shown_areas();
    // Skip full-screen copies when the screen is idle, nothing is behind,
    // no video is shown, and the user did not trigger a manual check.
    if seen == c.watch.seen
        && c.watch.last_pictures == Some(pictures)
        && !c.watch.tracking
        && video.is_empty()
    {
        c.watch.next = Some(now + watch_interval(size, false, None));
        return;
    }
    let w = &mut c.watch;
    let playing = (!video.is_empty()).then_some(false);
    let Some((width, height, _)) = latest.read(None, &mut w.screen) else {
        w.next = Some(now + watch_interval(size, w.tracking, playing));
        return;
    };
    if c.size != Some((width, height)) {
        w.next = Some(now + watch_interval(size, w.tracking, playing));
        return;
    }
    mark_video_cells(&mut w.video_cells, (width, height), &video);
    let all_video = !w.video_cells.is_empty() && w.video_cells.iter().all(|&v| v);
    let whole = Rect::new(0, 0, width, height);
    if !all_video
        && !c
            .receiver
            .engine
            .mirrored(c.receiver.layer(SCREEN_LAYER), whole, &mut w.mirror)
    {
        w.next = Some(now + watch_interval(size, w.tracking, playing));
        return;
    }
    let found = look_marked(w, (width, height), now);
    w.last_pictures = Some(pictures);
    // Only non-video stale cells warrant tight polling; diagnostic `still`
    // cells under active video must not pin `watch` to high-frequency copies.
    w.tracking = w.behind.iter().any(Option::is_some);
    // Only use the relaxed full-video cadence when video actually covers every
    // cell; partial video (e.g. a video inside one browser tab) still needs
    // prompt stale-cell detection around the tab bar and window chrome.
    let video_cover = playing.map(|_| all_video);
    w.next = Some(now + watch_interval((width, height), w.tracking, video_cover));
    let name = &c.receiver.name;
    if seen != w.seen {
        w.seen = seen;
        let (cells, area, oldest) = behind_now(w, now);
        say!(
            program, "{name}: black box: the user saw something: {cells} cells of {CELL} px lack the screen now{}; waiting to go: {:?}, rows above waiting: {}, video: {}",
            area.map_or(String::new(), |r| format!(", within {},{} ({}x{}), the oldest for {} ms", r.x, r.y, r.w, r.h, oldest.as_millis())),
            c.unsent, !c.pace.idle(), shown(&video)
        );
    }
    if let Some((r, age)) = found.late {
        let waiting = format!("{:?}", c.unsent);
        let again = send_again(&mut c.unsent, &mut c.waiting_since, r, now);
        // Whether it waited already or not, it goes first in the next
        // frame: what waits behind the pace of a large change may wait
        // there for many frames.
        c.pace.resend(r);
        say!(
            program, "{name}: black box: the device shows an old picture at {},{} ({}x{}) for {} ms; waiting to go: {waiting}, rows above waiting: {}, video: {}{}",
            r.x, r.y, r.w, r.h, age.as_millis(), !c.pace.idle(), shown(&video),
            if again { "; sent again" } else { "" }
        );
    }
    if let Some((r, age)) = found.caught {
        say!(
            program,
            "{name}: black box: {},{} ({}x{}) caught up after {} ms",
            r.x,
            r.y,
            r.w,
            r.h,
            age.as_millis()
        );
    }
    let released = c.video.release(&found.still, now);
    for &part in released.left.iter().chain(&released.queued) {
        send_again(&mut c.unsent, &mut c.waiting_since, part, now);
        c.pace.resend(part);
    }
    let within = |parts: &[Rect]| {
        let r = parts.iter().copied().reduce(Rect::union)?;
        Some(format!("{},{} ({}x{})", r.x, r.y, r.w, r.h))
    };
    let (out, queued) = (within(&released.left), within(&released.queued));
    if let (Some(r), true) = (found.lingering, out.is_some() || queued.is_some()) {
        say!(
            program, "{name}: black box: the video still shows at {},{} ({}x{}) over a picture still for {} s; {}",
            r.x, r.y, r.w, r.h, LINGERS.as_secs(),
            [
                out.map(|o| format!("taken out of the video within {o}")),
                queued.map(|q| format!("its exact pixels go first within {q}, then it leaves the video")),
            ].into_iter().flatten().collect::<Vec<_>>().join("; ")
        );
    }
}

/// Queues `late` to go again with what waits, unless it waits already, as
/// it does behind the pace of a large change: whatever left it behind, it
/// goes now, not at the next check of the whole screen, seconds later.
/// Returns whether it was queued.
fn send_again(unsent: &mut Changed, since: &mut Option<Instant>, late: Rect, now: Instant) -> bool {
    let waits = match *unsent {
        Changed::Everything => true,
        Changed::Area(r) => crate::motion::intersection(r, late) == Some(late),
        Changed::Nothing => false,
    };
    if !waits {
        *unsent = unsent.and(Changed::Area(late));
        *since = since.or(Some(now));
    }
    !waits
}

/// Where the video shows, short: how many areas and pixels, within what.
fn shown(video: &[Rect]) -> String {
    let Some(&first) = video.first() else {
        return "none".to_owned();
    };
    let within = video.iter().fold(first, |a, r| a.union(*r));
    let pixels: u64 = video.iter().map(|r| u64::from(r.w) * u64::from(r.h)).sum();
    format!(
        "{} areas, {pixels} pixels, within {},{} ({}x{})",
        video.len(),
        within.x,
        within.y,
        within.w,
        within.h
    )
}

/// What one look found: cells behind for long, and for how long; cells
/// that caught up, and after how long; cells the video shows over though
/// they stand still.
#[derive(Debug, Default, PartialEq)]
struct Found {
    late: Option<(Rect, Duration)>,
    caught: Option<(Rect, Duration)>,
    lingering: Option<Rect>,
    /// The cells of `lingering`, each.
    still: Vec<Rect>,
}

/// Marks every `CELL`-sized grid cell overlapped by any rect in `video`, in
/// O(cells + video_tiles) instead of scanning all video rects per cell.
fn mark_video_cells(mask: &mut Vec<bool>, (width, height): (u32, u32), video: &[Rect]) {
    let (columns, rows) = (width.div_ceil(CELL), height.div_ceil(CELL));
    let count = (columns * rows) as usize;
    mask.clear();
    mask.resize(count, false);
    let whole = Rect::new(0, 0, width, height);
    for &v in video {
        let Some(v) = intersection(v, whole) else {
            continue;
        };
        let r0 = v.y / CELL;
        let r1 = (v.y + v.h).div_ceil(CELL).min(rows);
        let c0 = v.x / CELL;
        let c1 = (v.x + v.w).div_ceil(CELL).min(columns);
        for row in r0..r1 {
            let start = (row * columns + c0) as usize;
            let end = (row * columns + c1) as usize;
            mask[start..end].fill(true);
        }
    }
}

/// Compares `w.screen` with `w.mirror`, both `size`, cell by cell at `now`,
/// outside the areas where `video` shows.
#[cfg(test)]
fn look(w: &mut Watch, (width, height): (u32, u32), video: &[Rect], now: Instant) -> Found {
    mark_video_cells(&mut w.video_cells, (width, height), video);
    look_marked(w, (width, height), now)
}

/// Compares `w.screen` with `w.mirror` using the already-populated
/// `w.video_cells` mask (when every cell is covered by video, `w.mirror` is
/// never read and need not have been copied).
fn look_marked(w: &mut Watch, (width, height): (u32, u32), now: Instant) -> Found {
    let whole = Rect::new(0, 0, width, height);
    let (columns, rows) = (width.div_ceil(CELL), height.div_ceil(CELL));
    if w.size != (width, height) {
        w.size = (width, height);
        w.behind = vec![None; (columns * rows) as usize];
        w.still = vec![(0, None); (columns * rows) as usize];
    }
    let mut found = Found::default();
    for row in 0..rows {
        for column in 0..columns {
            let i = (row * columns + column) as usize;
            let cell = Rect::new(column * CELL, row * CELL, CELL, CELL);
            let cell = intersection(cell, whole).unwrap_or(whole);
            let screen = sum(&w.screen, width, cell);
            // Where the video shows, the exact pixels below it may wait.
            if w.video_cells[i] {
                w.behind[i] = None;
                let (was, since) = w.still[i];
                let since = if was == screen {
                    since.or(Some((now, false)))
                } else {
                    None
                };
                w.still[i] = (screen, since);
                if let Some((from, false)) = since {
                    if now - from >= LINGERS {
                        found.lingering = Some(found.lingering.map_or(cell, |r| r.union(cell)));
                        found.still.push(cell);
                        w.still[i].1 = Some((from, true));
                    }
                }
                continue;
            }
            w.still[i] = (screen, None);
            let same = screen == sum(&w.mirror, width, cell);
            match (same, w.behind[i]) {
                (false, None) => w.behind[i] = Some((now, false)),
                (false, Some((from, false))) if now - from >= LATE => {
                    let r = found.late.map_or(cell, |(r, _)| r.union(cell));
                    found.late = Some((r, now - from));
                    w.behind[i] = Some((from, true));
                }
                (true, Some((from, true))) => {
                    let r = found.caught.map_or(cell, |(r, _)| r.union(cell));
                    found.caught = Some((r, now - from));
                    w.behind[i] = None;
                }
                (true, Some(_)) => w.behind[i] = None,
                _ => {}
            }
        }
    }
    found
}

/// The cells behind the screen at `now`: how many, the area they lie in,
/// and how long the oldest has been behind.
fn behind_now(w: &Watch, now: Instant) -> (usize, Option<Rect>, Duration) {
    let columns = w.size.0.div_ceil(CELL);
    let mut count = 0;
    let mut area: Option<Rect> = None;
    let mut oldest = Duration::ZERO;
    for (i, behind) in w.behind.iter().enumerate() {
        let Some((from, _)) = behind else { continue };
        let i = i as u32;
        let cell = Rect::new((i % columns) * CELL, (i / columns) * CELL, CELL, CELL);
        count += 1;
        area = Some(area.map_or(cell, |r| r.union(cell)));
        oldest = oldest.max(now - *from);
    }
    (count, area, oldest)
}

#[cfg(test)]
mod tests;
