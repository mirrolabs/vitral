// SPDX-License-Identifier: AGPL-3.0-only
//! A screen served to one receiver frame by frame, at 60 frames a second of
//! simulated time, through the sender's own decisions: what moves and what
//! a finger does ([`Latest`], [`crate::motion`]), what a frame's lossless
//! updates cost ([`super::cost`]), the video layer's tiles
//! ([`crate::video::SimTiles`]) and the engine, whose messages are counted
//! as the link would carry them. The video layer is taken as warm, as it is
//! once a receiver that decodes video came; it shows and hides as
//! `ReceiverVideo::rest` has it for a receiver that takes masks, and each
//! picture it sends is counted at its encoder's mean rate for H.264 over
//! the whole screen, its rate buffer's, the most a picture of it weighs at
//! that rate. No pacing in bands: each frame sends all that changed.
//!
//! It replays a selection rectangle drawn by a finger over a photograph, as
//! on a desktop, and a page of text scrolled by one, before and after
//! drags that are not scrolls go as video ([`Latest::drag_frame`]); and, on
//! a screen whose windows are listed with each picture ([`listed`]), menus
//! that open and close ([`start`]). Run
//! `cargo test -p vitral-sender --features video --release -- --ignored
//! --nocapture drag_numbers` for the figures at 1920 by 1080.

use std::time::{Duration, Instant};

use vitral_engine::{Engine, EngineConfig};
use vitral_proto::{caps, touch, Message, Rect, Role, VERSION};

use super::cost::Cost;
use super::{Changed, Latest};
use crate::motion::{intersection, TILE};
use crate::video::SimTiles;

const FRAME: Duration = Duration::from_micros(16_667);
const LAYER: u32 = 1;

/// What one run sent.
#[derive(Debug, Default)]
pub(super) struct Report {
    /// Lossless bytes while the finger was down, and after it lifted.
    pub exact: u64,
    pub after: u64,
    /// Frames over 150 KB while the finger was down.
    pub heavy: u32,
    /// The largest frame, lossless bytes and video.
    pub largest: u64,
    /// Tiles that still show the video at the end, the finger lifted.
    pub shown_at_end: usize,
    /// Video pictures sent, and their bytes at the encoder's mean rate.
    pub video: u32,
    pub video_bytes: u64,
    /// From the first change the finger made to the first video picture.
    pub to_video: Option<Duration>,
    /// Rows the receiver was told to copy (`LayerCopy`).
    pub copies: u32,
    /// Each frame's look at the tiles, from the second frame.
    pub looks: Vec<Look>,
    /// Tiles that show no video at the end and whose exact pixels the
    /// receiver lacks: a picture left behind.
    pub stale_at_end: usize,
    /// Frames after which some tile showed no video and lacked its exact
    /// pixels: an old picture shown.
    pub stale_frames: u32,
    /// Frames in which tiles left the video, and those of them that
    /// carried exact pixels of a tile that left.
    pub left: (u32, u32),
}

/// One frame's tiles, on the grid of [`crate::motion::TILE`].
#[derive(Debug)]
pub(super) struct Look {
    /// Whether the video layer is hidden.
    pub hidden: bool,
    /// The tiles where the receiver shows the video: none while hidden.
    pub shown: Vec<bool>,
    /// The tiles whose pixels this frame changed.
    pub changed: Vec<bool>,
    /// The tiles where the receiver shows the video once the frame is
    /// committed: without those that left with their last exact pixels.
    pub committed: Vec<bool>,
}

/// A run: the screen's size, the picture of each frame drawn into the
/// buffer, and what the finger does at each.
pub(super) struct Run<'a> {
    pub size: (u32, u32),
    pub frames: u32,
    pub picture: &'a dyn Fn(u32, &mut [u32]),
    pub finger: &'a dyn Fn(u32) -> Option<(u8, i32, i32)>,
}

/// Serves `run`, with drags that are not scrolls told apart if `new`.
pub(super) fn serve(run: &Run<'_>, new: bool) -> Report {
    serve_on(run, new, false)
}

/// [`serve`], on a screen that is `steady` or not ([`Latest::set_steady`]).
pub(super) fn serve_on(run: &Run<'_>, new: bool, steady: bool) -> Report {
    serve_with(run, new, steady, None)
}

/// [`serve_on`], on a steady screen whose windows, `listed` with each
/// picture, decide where the video shows ([`Latest::set_window_aware`]).
pub(super) fn serve_listed(run: &Run<'_>, listed: &Listed<'_>) -> Report {
    serve_with(run, true, true, Some(listed))
}

fn serve_with(run: &Run<'_>, new: bool, steady: bool, listed: Option<&Listed<'_>>) -> Report {
    let (w, h) = run.size;
    let latest = Latest::default();
    latest.set_steady(steady);
    latest.set_window_aware(listed.is_some());
    let mut windows = Windows::default();
    let mut engine = Engine::new(EngineConfig::default());
    engine
        .accept_hello(&Message::Hello {
            version: VERSION,
            role: Role::Receiver,
            caps: caps::ALL,
        })
        .expect("hello");
    engine.add_output(0, w, h, 60_000).expect("output");
    engine.create_layer(LAYER, 0, w, h).expect("layer");
    engine.set_rough(true);
    let start = Instant::now();
    let mut buffer = vec![0u32; (w * h) as usize];
    let mut screen = vec![0u32; (w * h) as usize];
    // The first picture, sent before the run.
    (run.picture)(0, &mut buffer);
    windows.list(&latest, listed, 0, start);
    record(&latest, run.size, &buffer, start);
    latest.take(Duration::ZERO);
    screen.copy_from_slice(&buffer);
    let mut receiver = screen.clone();
    engine
        .update_layer(LAYER, Rect::new(0, 0, w, h), &screen)
        .expect("first");
    engine.commit(0, 0).expect("commit");
    // A warm layer, hidden: what `ReceiverVideo` holds.
    let (mut tiles, mut hidden, mut pending) = (SimTiles::new(w, h), true, false);
    tiles.set_steady(steady);
    let mut seen: Option<Instant> = None;
    let mut cost = Cost::default();
    let picture_bytes = picture_bytes(w, h);
    let mut report = Report::default();
    let (mut down, mut began) = (false, None);
    for i in 1..run.frames {
        let now = start + FRAME * i;
        (run.picture)(i, &mut buffer);
        windows.list(&latest, listed, i, now);
        record(&latest, run.size, &buffer, now);
        let changed = changed_tiles(&screen, &buffer, w);
        screen.copy_from_slice(&buffer);
        let news = latest.take(Duration::ZERO);
        pending |= news.changed != Changed::Nothing;
        let mut unsent = news.changed;
        // The serving loop's top: whether what moves goes as video.
        let showing = !hidden && tiles.shown() > 0;
        latest.press(showing, cost.worth_video(now));
        let sustained = latest.video_playing_at(now);
        let starts = sustained || latest.burst_at(now);
        let goes_on = sustained || latest.going_on_at(now);
        if down && news.changed != Changed::Nothing {
            began.get_or_insert(now);
        }
        // The receiver's input.
        if let Some((phase, x, y)) = (run.finger)(i) {
            down = phase == touch::DOWN || phase == touch::MOVE;
            let msg = Message::Touch {
                output: 0,
                id: 1,
                phase,
                x,
                y,
                size: 0,
            };
            latest.input_at(&msg, now);
        }
        if let Some(msg) = listed.and_then(|l| (l.input)(i)) {
            latest.input_at(&msg, now);
        }
        // `rest`: shown while something moves, hidden once it is still
        // and no tile has shown it for a while (or at once if empty while
        // exact copies hold video back).
        let hold_exact = latest.held_exact_at(now);
        let moving = if hidden { starts } else { goes_on };
        let still = !moving && (hidden || tiles.rests(now) || (hold_exact && tiles.shown() == 0));
        if still != hidden {
            hidden = still;
            pending |= !still;
            if !still {
                tiles.woke(now);
            }
        }
        let (touched, at) = latest.tiles_since(seen, (0, 0));
        let touched = if seen.is_none() { Vec::new() } else { touched };
        seen = at;
        let shows = !hidden;
        let touched = windows.filter(&latest, (w, h), touched, (&mut tiles, shows), now);
        let busy = pending || unsent != Changed::Nothing;
        let (moved, refill) = tiles.look(touched, now, (!hidden, busy, latest.dragging()));
        pending |= moved;
        let looked: Vec<bool> = tiles.mask().iter().map(|&s| s && !hidden).collect();
        let whole = Rect::new(0, 0, w, h);
        for r in refill.into_iter().filter_map(|r| intersection(r, whole)) {
            unsent = unsent.and(Changed::Area(r));
        }
        // The screen layer: what changed outside the video's tiles.
        let parts = match unsent {
            Changed::Nothing => Vec::new(),
            Changed::Area(r) => tiles.outside(r),
            Changed::Everything => tiles.outside(Rect::new(0, 0, w, h)),
        };
        let mut pixels = 0u64;
        let mut refilled = vec![false; looked.len()];
        for part in parts {
            for (tile, went) in changed_tiles_of(part, w).into_iter().zip(&mut refilled) {
                *went |= tile;
            }
            engine
                .update_layer(LAYER, part, &cut(&screen, w, part))
                .expect("update");
            for y in part.y..part.y + part.h {
                let at = (y * w + part.x) as usize..(y * w + part.x + part.w) as usize;
                receiver[at.clone()].copy_from_slice(&screen[at]);
            }
            pixels += u64::from(part.w) * u64::from(part.h);
        }
        // The regions whose last exact pixels this frame carries leave the
        // video in it (`ReceiverVideo::leave_filled`).
        tiles.leave_filled(now);
        let committed: Vec<bool> = tiles.mask().iter().map(|&s| s && !hidden).collect();
        let left = |i: usize| looked[i] && !committed[i];
        if (0..looked.len()).any(left) {
            report.left.0 += 1;
            report.left.1 += u32::from((0..looked.len()).any(|i| left(i) && refilled[i]));
        }
        let behind = changed_tiles(&receiver, &screen, w);
        report.stale_frames += u32::from(behind.iter().zip(&committed).any(|(&b, &s)| b && !s));
        report.looks.push(Look {
            hidden,
            shown: looked,
            changed,
            committed,
        });
        // The video layer's picture, while it shows.
        let mut video = 0u64;
        if !hidden && tiles.shown() > 0 && pending {
            pending = false;
            video = picture_bytes;
            report.video += 1;
            report.video_bytes += video;
            if let (None, Some(began)) = (report.to_video, began) {
                report.to_video = Some(now.saturating_duration_since(began));
            }
        }
        let messages = engine.commit(0, 0).expect("commit");
        report.copies += messages
            .iter()
            .filter(|m| matches!(m, Message::LayerCopy { .. }))
            .count() as u32;
        let exact: u64 = messages
            .iter()
            .map(|m| vitral_proto::encode(m).len() as u64)
            .sum();
        let scrolled = engine.take_scrolled();
        if new {
            latest.drag_frame_at(scrolled, pixels, now);
        }
        if scrolled {
            latest.scrolled_at(now);
        }
        let sent = exact + video;
        cost.add(now, sent as usize, pixels, Duration::ZERO);
        latest.frame_sent_at(sent, false, now);
        report.largest = report.largest.max(sent);
        if down {
            report.exact += exact;
            report.heavy += u32::from(sent > 150 << 10);
        } else if began.is_some() {
            report.after += exact;
        }
    }
    report.shown_at_end = if hidden { 0 } else { tiles.shown() };
    let shown = tiles.mask().iter().map(|&s| s && !hidden);
    let behind = changed_tiles(&receiver, &screen, w);
    report.stale_at_end = behind.iter().zip(shown).filter(|&(&b, s)| b && !s).count();
    report
}

/// A picture of the encoder's mean rate for H.264 at 60 pictures a second
/// over a screen of `w` by `h` (`vitral_video::EncoderConfig`).
pub(super) fn picture_bytes(w: u32, h: u32) -> u64 {
    let (w, h) = (
        u64::from(w.next_multiple_of(16)),
        u64::from(h.next_multiple_of(16)),
    );
    let rate = (w * h * (30 + 30 / 4) * 3 / 16).clamp(200_000, 30_000_000);
    rate / 8 / 60
}

/// Records `picture` as the recorder does: what changed, row by row.
fn record(latest: &Latest, size: (u32, u32), picture: &[u32], at: Instant) {
    latest.record_with(size, at, |screen, rows| {
        rows.clear();
        let mut area: Option<Rect> = None;
        for (y, (old, new)) in screen
            .chunks_mut(size.0 as usize)
            .zip(picture.chunks(size.0 as usize))
            .enumerate()
        {
            let first = old.iter().zip(new).position(|(a, b)| a != b);
            let last = old.iter().zip(new).rposition(|(a, b)| a != b);
            let span = first.zip(last).map(|(a, b)| (a as u32, b as u32));
            if let Some((a, b)) = span {
                old.copy_from_slice(new);
                let row = Rect::new(a, y as u32, b - a + 1, 1);
                area = Some(area.map_or(row, |r| r.union(row)));
            }
            rows.push(span);
        }
        Some(area)
    });
}

/// The tiles, row by row, where `new` differs from `old`, a screen `w` wide.
fn changed_tiles(old: &[u32], new: &[u32], w: u32) -> Vec<bool> {
    let columns = w.div_ceil(TILE) as usize;
    let rows = (old.len() as u32 / w).div_ceil(TILE) as usize;
    let mut changed = vec![false; columns * rows];
    for (p, (a, b)) in old.iter().zip(new).enumerate() {
        if a != b {
            let (x, y) = (p as u32 % w, p as u32 / w);
            changed[(y / TILE) as usize * columns + (x / TILE) as usize] = true;
        }
    }
    changed
}

/// The tiles of a screen `w` wide and as high as `area` reaches, row by
/// row, that `area` reaches.
fn changed_tiles_of(area: Rect, w: u32) -> Vec<bool> {
    let columns = w.div_ceil(TILE);
    let rows = (area.y + area.h).div_ceil(TILE);
    let mut tiles = vec![false; (columns * rows) as usize];
    for r in area.y / TILE..rows {
        for c in area.x / TILE..(area.x + area.w).div_ceil(TILE).min(columns) {
            tiles[(r * columns + c) as usize] = true;
        }
    }
    tiles
}

/// The pixels of `area` of a screen `w` wide.
fn cut(screen: &[u32], w: u32, area: Rect) -> Vec<u32> {
    (area.y..area.y + area.h)
        .flat_map(|y| {
            let at = (y * w + area.x) as usize;
            screen[at..at + area.w as usize].iter().copied()
        })
        .collect()
}

mod field;
mod linger;
mod listed;
use listed::{Listed, Windows};
mod menu;
mod minimize;
mod ring;
mod start;
mod tests;
