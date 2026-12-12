// SPDX-License-Identifier: AGPL-3.0-only
//! A screen served to one receiver over a simulated link ([`link`]),
//! millisecond by millisecond, through the serving loop's own decisions:
//! what moves and what a finger does ([`Latest`], [`crate::motion`]), the
//! video layer's tiles ([`crate::video::SimTiles`]), the bands of exact
//! updates ([`super::pace`]), the rate of the link ([`crate::rate`]) and
//! flow control ([`crate::flow`], [`crate::inflight`]). The loop runs as
//! the sender's does: when a picture is recorded, input or an
//! acknowledgement comes, or every half [`crate::keep_alive::KEEP_ALIVE`].
//!
//! Pixels are not drawn: a picture is the areas it changes. An exact update
//! costs a fixed number of bytes a pixel, and the video's picture the
//! encoder's mean, or its rate buffer when much of the screen changed. The
//! receiver's side says, for each picture watched, how long after it was
//! recorded the receiver showed part of it, all of it, and all of it
//! exactly ([`Times`]).

use std::time::{Duration, Instant};

use vitral_proto::{Message, Rect};

use super::super::cost::Cost;
use super::super::latest::{Changed, Latest};
use super::fresh::Fresh;
use super::pace::Pace;
use crate::flow::Window;
use crate::inflight::{link_takes, InFlight};
use crate::motion::{intersection, TILE};
use crate::rate::Rate;
use crate::video::SimTiles;
use link::{Frame, Link, Receiver, Wire};

mod link;
mod room;
mod shadow;
mod strip;
mod tests;

/// One picture of a run: when it is recorded and the areas it changes; if
/// `copied`, content scrolled by whole rows, which the receiver copies; if
/// `scene`, another page, which the video codes at its rate buffer's size;
/// if `rests`, content that scrolled came to rest at whole rows, so that the
/// engine finds a copy of it in what the receiver had in each exact update
/// of it; and whether it is `watched` ([`Times`]).
#[derive(Clone, Default)]
pub(super) struct Picture {
    pub at: Duration,
    pub changed: Vec<Rect>,
    pub copied: bool,
    pub scene: bool,
    pub rests: bool,
    pub watched: bool,
}

/// A run: the screen's size, its pictures and the device's input, each in
/// order, and its length.
pub(super) struct Script {
    pub size: (u32, u32),
    pub pictures: Vec<Picture>,
    pub inputs: Vec<(Duration, Message)>,
    pub end: Duration,
    /// Where the windows keep what changes out of the video: a taskbar
    /// ([`crate::windows_map`]).
    pub exact: Option<Rect>,
}

/// How the screen is served: the pictures a second its frames are planned
/// for (`--fps`), the link, and what an exact pixel costs.
#[derive(Clone, Copy)]
pub(super) struct Setup {
    pub fps: u32,
    pub wire: Wire,
    pub per_pixel: f64,
    /// A steady screen (`crate::video::VideoSettings::steady`): its exact
    /// updates go within the bytes the link has room for ([`room`]).
    pub steady: bool,
}

/// How long after a picture was recorded the receiver showed some of the
/// tiles it changed, all of them, and all of them exactly; and in how many
/// steps the tiles it changed turned to it.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Times {
    pub first: Option<Duration>,
    pub whole: Option<Duration>,
    pub exact: Option<Duration>,
    pub steps: u32,
    /// The tiles that showed it after the last frame.
    new: usize,
}

/// What a run showed.
#[derive(Debug, Default)]
pub(super) struct Report {
    pub watched: Vec<Times>,
    /// When some tile of the receiver turned to a newer picture.
    pub updates: Vec<Duration>,
    /// Video pictures sent, and the bytes of all frames.
    pub video: u32,
    pub bytes: u64,
}

impl Report {
    /// The receiver's updates a second between `from` and `to`.
    pub(super) fn rate(&self, from: Duration, to: Duration) -> f64 {
        let n = self
            .updates
            .iter()
            .filter(|&&t| t >= from && t < to)
            .count();
        n as f64 / (to - from).as_secs_f64()
    }
}

/// What a frame's processing holds the loop for.
const WORK: Duration = Duration::from_millis(2);
/// The most frames flow control lets wait (`--max-in-flight`).
const IN_FLIGHT: u64 = 3;
/// The video's trailing pictures and how long after the last change.
const TRAILING: u8 = 2;
const FLUSH_AFTER: Duration = Duration::from_millis(60);
/// How long a hidden layer's area stays still before it takes a picture.
const REFRESH: Duration = Duration::from_millis(400);

/// The video layer as `ReceiverVideo` holds it for a receiver that takes
/// masks, warm.
struct Video {
    tiles: SimTiles,
    hidden: bool,
    pending: bool,
    flushing: u8,
    last_change: Duration,
    /// A new page waits for its next picture.
    scene: bool,
}

/// Serves `script` as `setup` says.
pub(super) fn run(script: &Script, setup: Setup) -> Report {
    let (w, h) = script.size;
    let whole = Rect::new(0, 0, w, h);
    let start = Instant::now();
    let at = |d: Duration| start + d;
    let latest = Latest::default();
    record(&latest, script.size, at(Duration::ZERO), &[whole]);
    latest.take(Duration::ZERO);
    latest.set_video(true);
    let mut video = Video {
        tiles: SimTiles::new(w, h),
        hidden: true,
        pending: false,
        flushing: 0,
        last_change: Duration::ZERO,
        scene: false,
    };
    let mut receiver = Receiver::new(w, h);
    let mut mirror = room::Mirror::new(w, h);
    let count = receiver.tiles();
    let columns = w.div_ceil(TILE);
    let mut last_changed = vec![0u32; count];
    let mut watched: Vec<(u32, Vec<usize>, Times)> = Vec::new();
    let (mut pace, mut cost, mut rate) = (Pace::default(), Cost::default(), Rate::default());
    let (mut window, mut in_flight) = (Window::default(), InFlight::default());
    let mut link = Link::new(setup.wire);
    let (mut unsent, mut waiting_since) = (Changed::Nothing, None::<Duration>);
    let (mut seen, mut looked) = (None, false);
    let (mut recorded, mut inputs) = (0usize, 0usize);
    let mut copy: Option<Rect> = None;
    let mut resting: Option<Rect> = None;
    let mut fresh_since = None;
    let mut report = Report::default();
    let (mut last_loop, mut busy_until, mut wake) = (Duration::ZERO, Duration::ZERO, false);
    let mut shown: Vec<u32> = vec![0; count];
    let mut sent_state = (vec![false; count], true);
    let mut t = Duration::ZERO;
    while t < script.end {
        t += Duration::from_millis(1);
        while let Some(p) = script.pictures.get(recorded).filter(|p| p.at <= t) {
            recorded += 1;
            record(&latest, script.size, at(p.at), &p.changed);
            let tiles = tiles_of(&p.changed, columns, count);
            for &i in &tiles {
                last_changed[i] = recorded as u32;
            }
            if p.copied {
                copy = p.changed.iter().copied().reduce(Rect::union);
            }
            video.scene |= p.scene;
            let area = p.changed.iter().copied().reduce(Rect::union);
            if p.rests {
                resting = area;
            } else if let (Some(r), Some(a)) = (resting, area) {
                resting = resting.filter(|_| intersection(r, a).is_none());
            }
            if p.watched {
                watched.push((recorded as u32, tiles, Times::default()));
            }
            wake = true;
        }
        while let Some((_, msg)) = script.inputs.get(inputs).filter(|(a, _)| *a <= t) {
            inputs += 1;
            latest.input_at(msg, at(t));
            pace.input(msg);
            wake = true;
        }
        for (arrived, frame) in link.arrivals(t) {
            receiver.compose(frame);
            let mut newer = false;
            for (i, s) in shown.iter_mut().enumerate() {
                let now = receiver.shows(i).0;
                newer |= now > *s;
                *s = now;
            }
            if newer {
                report.updates.push(arrived);
            }
            for (picture, tiles, times) in &mut watched {
                note(times, &receiver, *picture, tiles, arrived, &script.pictures);
            }
        }
        for (seq, trip) in link.acks(t) {
            let trip_us = trip.as_micros() as u64;
            if let Some(sent) = in_flight.acked(0, seq) {
                rate.acked(at(t), trip_us, sent, setup.fps, in_flight.bytes());
                window.record(trip_us);
            }
            wake = true;
        }
        if t.saturating_sub(last_loop) >= crate::keep_alive::KEEP_ALIVE / 2 {
            wake = true;
        }
        if !wake || t < busy_until {
            continue;
        }
        (wake, last_loop) = (false, t);
        let now = at(t);
        // The serving loop's top.
        let news = latest.take(Duration::ZERO);
        if news.changed != Changed::Nothing {
            unsent = unsent.and(news.changed);
            waiting_since = waiting_since.or(news.since.map(|s| s - start));
            (video.pending, video.flushing, video.last_change) = (true, TRAILING, t);
        }
        let showing = !video.hidden && video.tiles.shown() > 0;
        latest.press(showing, cost.worth_video(now));
        let sustained = latest.video_playing_at(now);
        let (starts, goes_on) = (
            sustained || latest.burst_at(now),
            sustained || latest.going_on_at(now),
        );
        let hold_exact = latest.held_exact_at(now);
        // Flow control ([`crate::held`]).
        let frames = window.allowed_frames(setup.fps, IN_FLIGHT);
        if link.unacknowledged() as u64 >= frames
            || !in_flight.room(window.shortest())
            || !link_takes(link.queued(t))
        {
            continue;
        }
        let budget = rate.frame_budget(setup.fps);
        // `follow_video`: the layer rests or shows, and its tiles follow.
        let moving = if video.hidden { starts } else { goes_on };
        let tiles = &mut video.tiles;
        let still =
            !moving && (video.hidden || tiles.rests(now) || hold_exact && tiles.shown() == 0);
        if still != video.hidden {
            video.hidden = still;
            if !still {
                video.pending = true;
                tiles.woke(now);
            }
        }
        let (touched, latest_at) = latest.tiles_since(seen, (0, 0));
        seen = latest_at;
        let mut touched = if looked { touched } else { Vec::new() };
        looked = true;
        let kept = |(c, r): (u32, u32)| Rect::new(c * TILE, r * TILE, TILE, TILE);
        let visible = touched.clone();
        touched.retain(|&t| {
            !script
                .exact
                .is_some_and(|e| intersection(e, kept(t)).is_some())
        });
        let busy = video.pending || unsent != Changed::Nothing;
        let shows = !video.hidden;
        let (moved, refill) = tiles.look(touched, now, (shows, busy, latest.dragging()));
        video.pending |= moved;
        // Small changes outside the video go first ([`super::pace::look`]).
        let mask = video.tiles.mask();
        let shows = |(c, r): (u32, u32)| mask.get((r * columns + c) as usize) == Some(&true);
        pace.ahead(&visible, |t| !video.hidden && shows(t), script.size);
        for r in refill.into_iter().filter_map(|r| intersection(r, whole)) {
            unsent = unsent.and(Changed::Area(r));
            waiting_since = waiting_since.or(Some(t));
        }
        let quiet = video.hidden || video.tiles.shown() == 0;
        let due = if quiet {
            video.pending && t.saturating_sub(video.last_change) >= REFRESH
        } else {
            video.pending
                || video.flushing > 0 && t.saturating_sub(video.last_change) >= FLUSH_AFTER
        };
        // The engine sends a mask or a placement that changed, if nothing else.
        let told = (video.tiles.mask().to_vec(), video.hidden);
        if unsent == Changed::Nothing && !due && told == sent_state {
            continue;
        }
        sent_state = told;
        let mut frame = Frame::default();
        let mut pixels = 0u64;
        let picture = recorded as u32;
        // Content scrolled by whole rows: the receiver copies it, and only
        // what it uncovered goes ([`super::copies`]).
        let copied = match copy.take() {
            Some(area) if video.tiles.shown() == 0 || video.hidden => {
                pace.clear_waiting();
                unsent = Changed::Nothing;
                frame.exact.push((area, picture));
                pixels = u64::from(area.w) * 64;
                true
            }
            _ => false,
        };
        let film = !video.hidden && video.tiles.shown() > 0;
        // Where no video shows in what waits goes first ([`super::pace::look`]).
        let seen = (setup.steady && film)
            .then(|| pace.waiting(unsent, Some(script.size)))
            .flatten()
            .and_then(|area| video.tiles.seen(area));
        pace.seen(seen);
        let planned = pace.frame(unsent, Some(script.size), budget, None, |r| {
            video.tiles.outside(r)
        });
        let parts = planned
            .first
            .into_iter()
            .chain(planned.parts.unwrap_or_default());
        // A steady screen's parts go within the link's room ([`room`]).
        let room =
            crate::held::exact_room(budget, in_flight.bytes(), window.shortest(), false, film);
        let steady = setup.steady.then(|| {
            let cost = (setup.per_pixel, room.unwrap_or(usize::MAX));
            mirror.send(parts.clone(), picture, &last_changed, cost)
        });
        let (parts, left) = match &steady {
            Some(went) => (went.parts.clone(), went.left.clone()),
            None => (parts.collect(), Vec::new()),
        };
        let (fresh, seen_fresh) = Fresh::since(&latest, fresh_since);
        fresh_since = seen_fresh;
        let mut found = false;
        for part in parts {
            pixels += part.area();
            frame.exact.push((part, picture));
            let rests = resting.is_some_and(|r| intersection(r, part).is_some());
            found |= rests && fresh.reaches(part);
        }
        // The engine copies rows of content come to rest from what the
        // receiver had ([`vitral_engine::Engine::update_layer`]); only a
        // copy in what changed since the last frame scrolls ([`super::fresh`]).
        let copied = copied || found;
        unsent = planned.later;
        if let Some(went) = &steady {
            pace.went(went.pixels, left.is_empty());
            video.tiles.unsent(&left, now);
            let left = left.iter().copied().reduce(Rect::union);
            unsent = unsent.and(left.map_or(Changed::Nothing, Changed::Area));
        }
        // The regions whose last exact pixels this frame carries leave the
        // video in it (`ReceiverVideo::leave_filled`).
        video.tiles.leave_filled(now);
        sent_state.0 = video.tiles.mask().to_vec();
        let exact_bytes = match &steady {
            Some(went) => went.bytes,
            None => (pixels as f64 * setup.per_pixel) as usize,
        };
        frame.bytes = exact_bytes;
        if due {
            let mean = super::super::sim::picture_bytes(w, h) as usize;
            frame.bytes += if video.scene { mean * 6 } else { mean };
            frame.video = Some(picture);
            report.video += 1;
            if video.pending {
                video.pending = false;
            } else {
                video.flushing = video.flushing.saturating_sub(1);
            }
            video.scene = false;
        }
        (frame.mask, frame.hidden) = (video.tiles.mask().to_vec(), video.hidden);
        latest.drag_frame_at(copied, pixels, now);
        if copied {
            latest.scrolled_at(now);
        }
        let all_sent = unsent == Changed::Nothing && pace.idle();
        let bytes = frame.bytes;
        report.bytes += bytes as u64;
        let seq = link.send(t, frame);
        in_flight.sent(0, seq, bytes, all_sent);
        let waited = waiting_since.take().map_or(Duration::ZERO, |s| t - s);
        cost.add(now, bytes, pixels, waited);
        pace.coded(exact_bytes, pixels);
        latest.frame_sent_at(bytes as u64, !all_sent, now);
        busy_until = t + WORK;
    }
    report.watched = watched.into_iter().map(|(_, _, times)| times).collect();
    report
}

/// Notes what the receiver shows of picture `picture`, whose `tiles`
/// changed, as a frame arrives at `arrived`.
fn note(
    times: &mut Times,
    receiver: &Receiver,
    picture: u32,
    tiles: &[usize],
    arrived: Duration,
    pictures: &[Picture],
) {
    let recorded = pictures[picture as usize - 1].at;
    let after = arrived.saturating_sub(recorded);
    let (mut new, mut exact) = (0, 0);
    for &i in tiles {
        let (shows, is_exact) = receiver.shows(i);
        new += usize::from(shows >= picture);
        exact += usize::from(shows >= picture && is_exact);
    }
    if new > times.new {
        times.first.get_or_insert(after);
        times.steps += 1;
        times.new = new;
    }
    if new == tiles.len() {
        times.whole.get_or_insert(after);
    }
    if exact == tiles.len() {
        times.exact.get_or_insert(after);
    }
}

/// The tiles, by index, that `areas` reach on a grid `columns` wide.
fn tiles_of(areas: &[Rect], columns: u32, count: usize) -> Vec<usize> {
    let mut reached = vec![false; count];
    for r in areas {
        for row in r.y / TILE..(r.y + r.h).div_ceil(TILE) {
            for column in r.x / TILE..(r.x + r.w).div_ceil(TILE).min(columns) {
                if let Some(tile) = reached.get_mut((row * columns + column) as usize) {
                    *tile = true;
                }
            }
        }
    }
    (0..count).filter(|&i| reached[i]).collect()
}

/// Records a picture of `size` at `at` that changed `areas`.
fn record(latest: &Latest, size: (u32, u32), at: Instant, areas: &[Rect]) {
    latest.record_with(size, at, |_, rows| {
        rows.clear();
        rows.resize(size.1 as usize, None);
        for r in areas {
            for y in r.y..(r.y + r.h).min(size.1) {
                let (a, b) = (r.x, r.x + r.w - 1);
                let row = &mut rows[y as usize];
                *row = Some(row.map_or((a, b), |(x0, x1)| (x0.min(a), x1.max(b))));
            }
        }
        Some(areas.iter().copied().reduce(Rect::union))
    });
}
