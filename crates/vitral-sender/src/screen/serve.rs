// SPDX-License-Identifier: AGPL-3.0-only
//! A recorded screen sent to the receivers that show it, in a thread of its
//! own: what changed of it, the cursor, and, where a video plays, that area
//! as a video layer to receivers that decode video ([`crate::video`]). Their
//! input goes to the desktop through an [`Input`]. The screen outlives
//! receivers: when one leaves, it stays until it comes back.

use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use vitral_proto::Rect;

use super::cost::Cost;
use super::cursor_size::DeviceCursor;
use super::latest::{Changed, CursorImage, FastCursorGuard, Latest, Pointer};
use super::moves::{split, WindowRect};
use crate::video::{Moving, ReceiverVideo, VideoPlace, VideoSettings};
use crate::{ConnectedReceiver, Result};

mod check;
mod copies;
mod cursor;
mod exact;
mod first;
mod focus;
mod follow;
mod fresh;
mod input;
mod late;
use input::pass_input;
pub use input::Input;
mod listing;
mod motion_log;
mod output;
use output::start_output;
mod pace;
#[cfg(test)]
mod sim;
mod watch;
pub use watch::mark_seen;
mod welcome;
mod why_exact;
use welcome::welcome;

/// The layer that carries the screen's exact pixels.
const SCREEN_LAYER: u32 = 1;
/// The video layer, above the screen's.
const VIDEO_LAYER: u32 = 2;

/// How a screen serves its receivers.
#[derive(Debug, Clone, Copy)]
pub struct Serving {
    /// The program, for messages.
    pub program: &'static str,
    /// The cursor is recorded apart from the picture and sent as the
    /// receiver's: a receiver whose pointer drives the desktop then hides
    /// its own.
    pub sends_cursor: bool,
    /// Frames that may wait for an acknowledgement (`--max-in-flight`).
    pub max_in_flight: u64,
    /// Print timings once a second (`--stats`).
    pub stats: bool,
    /// End the program when a receiver leaves (`--once`).
    pub once: bool,
    /// How the video area is sent.
    pub video: VideoSettings,
    /// The windows listed in stacking order with each picture decide where
    /// the video shows, and how a moved window is copied (`windows_map`).
    pub window_aware: bool,
}

/// A recorded screen: where input goes, its pictures, and the desktop's
/// windows, where devices may bring them ([`crate::bring`]).
pub struct Screen<I: Input> {
    pub input: I,
    pub latest: Arc<Latest>,
    pub windows: Option<crate::bring::Here>,
}

/// A connected receiver and what it lacks of the screen.
struct Connected {
    receiver: ConnectedReceiver,
    /// What this receiver lacks of the screen, and since when.
    unsent: Changed,
    waiting_since: Option<Instant>,
    /// The pixels being sent, kept between frames.
    scratch: Vec<u32>,
    /// Size of the output the receiver was told about.
    size: Option<(u32, u32)>,
    video: ReceiverVideo,
    /// Where the windows were in the last picture sent.
    windows: Vec<WindowRect>,
    /// What its frames cost of late.
    cost: Cost,
    /// The screen's count of changed pictures when last looked at.
    pictures: Option<u64>,
    motion_log: motion_log::MotionLog,
    first: first::First,
    /// The cursor as this device shows it ([`super::cursor_size`]).
    cursor: DeviceCursor,
    cursor_pace: cursor::CursorPace,
    fast_cursor: Option<FastCursorGuard>,
    exactness: check::Exactness,
    pace: pace::Pace,
    /// Where the device's hand acts, sent first ([`focus`]).
    focus: focus::Focus,
    watch: watch::Watch,
    /// What it was told of the desktop's windows ([`listing`]).
    listed: crate::bring::Sent,
    /// What held its frames since the last went ([`late`]).
    late: late::Late,
    /// What it was shown of the windows ([`crate::windows_map`]).
    aware: crate::windows_map::Aware,
    why_exact: why_exact::WhyExact,
    /// When the latest picture its frames looked at arrived ([`fresh`]).
    fresh: Option<Instant>,
    /// Atomic whole-frame state for desktop/shell changes kept out of video.
    exact_whole: follow::ExactWhole,
}

impl Connected {
    fn new(mut receiver: ConnectedReceiver, program: &'static str) -> Self {
        receiver.engine.set_rough(true);
        let place = VideoPlace {
            layer: receiver.layer(VIDEO_LAYER),
            z: 1,
            program,
        };
        Self {
            cursor: DeviceCursor::new(receiver.engine.takes_fine_cursor()),
            cursor_pace: cursor::CursorPace::default(),
            fast_cursor: None,
            receiver,
            unsent: Changed::Everything,
            waiting_since: Some(Instant::now()),
            scratch: Vec::new(),
            size: None,
            video: ReceiverVideo::new(place),
            windows: Vec::new(),
            cost: Cost::default(),
            pictures: None,
            motion_log: Default::default(),
            first: Default::default(),
            exactness: Default::default(),
            watch: Default::default(),
            pace: Default::default(),
            focus: Default::default(),
            listed: Default::default(),
            late: Default::default(),
            aware: crate::windows_map::Aware::new(program),
            why_exact: Default::default(),
            fresh: None,
            exact_whole: Default::default(),
        }
    }
}

/// Serves `screen` to the receivers that `arrivals` brings, until a receiver
/// leaves with `--once`. A receiver of a device already shown takes its
/// place; receivers of different devices are served side by side. Each
/// receiver that leaves is reported on `left`.
pub fn serve<I: Input>(
    screen: Screen<I>,
    arrivals: mpsc::Receiver<ConnectedReceiver>,
    left: mpsc::Sender<()>,
    serving: Serving,
) -> Result<()> {
    let Screen {
        input,
        latest,
        windows,
    } = screen;
    let program = serving.program;
    let _watching = listing::watch(windows.as_ref(), &latest);
    latest.set_window_aware(serving.window_aware);
    let mut connected: Vec<Connected> = Vec::new();
    // The latest cursor, for receivers that come later: sent once changed.
    let mut pointer = Pointer::default();
    let mut image: Option<CursorImage> = None;
    let mut image_gen: u64 = 0;
    let mut video_area: Option<Rect> = None;
    crate::stopping::serving();
    loop {
        let stopping = crate::stopping::stopping();
        if stopping || latest.is_closed() {
            for c in connected.drain(..) {
                let mut release = |msg| {
                    let _ = input.deliver(msg);
                };
                if stopping {
                    c.receiver.stop(&mut release);
                } else {
                    c.receiver.let_go(&mut release);
                }
            }
            latest.set_showing(0);
            if stopping {
                crate::stopping::said_goodbye();
            }
            return Ok(());
        }
        // Pictures, the cursor, input and new receivers all end this wait.
        let wait = cursor::wait_timeout(&connected, crate::keep_alive::KEEP_ALIVE / 2);
        let news = latest.take(wait);
        // While the link cannot carry what changes exactly, what moves
        // across the screen is found as video too (`motion::pressed`).
        let now = Instant::now();
        if !connected.is_empty() {
            let engine_video = |c: &Connected| c.video.can_play(&c.receiver.engine, serving.video);
            latest.set_video(connected.iter().any(engine_video));
        }
        let playing = connected.iter().any(|c| c.video.showing());
        let costly = connected.iter_mut().any(|c| c.cost.worth_video(now));
        latest.press(playing, costly);
        let sustained = latest.video_playing();
        let moving = Moving {
            starts: sustained || latest.burst(),
            goes_on: sustained || latest.going_on(),
            hold_exact: latest.held_exact(),
        };
        let mut cursor_changed = false;
        if let Some(mut p) = news.pointer {
            if let Some(i) = p.image.take() {
                (image, image_gen) = (Some(i), image_gen.wrapping_add(1));
            }
            (pointer, cursor_changed) = (p, true);
        }
        if let Some(i) = news.cursor_image {
            (image, image_gen) = (Some(i), image_gen.wrapping_add(1));
        }
        while let Ok(arrived) = arrivals.try_recv() {
            welcome(&mut connected, arrived, &input, program);
        }
        // Devices to be shown another screen let go, to connect again.
        for device in latest.to_let_go() {
            let (going, staying) = std::mem::take(&mut connected)
                .into_iter()
                .partition(|c| c.receiver.device == device);
            connected = staying;
            for c in going {
                say!(program, "{}: goes to another screen", c.receiver.name);
                c.receiver.let_go(&mut |release| {
                    let _ = input.deliver(release);
                });
            }
        }
        let mut gone = Vec::new();
        for (index, c) in connected.iter_mut().enumerate() {
            match news.changed {
                Changed::Nothing => {}
                Changed::Area(r) => c.video.changed(r),
                Changed::Everything => c.video.changed_everywhere(),
            }
            if news.changed != Changed::Nothing {
                c.unsent = c.unsent.and(news.changed);
                c.waiting_since = c.waiting_since.or(news.since);
            }
            c.focus.caret(pointer.caret);
            let new_receiver = c.size.is_none();
            let cf = cursor::CursorFrame {
                now,
                changed: cursor_changed,
                pointer: &pointer,
                image: image.as_ref().map(|i| (image_gen, i)),
            };
            let served = pass_input(c, &input, &latest, program)
                .and_then(|()| c.receiver.check_answering(c.receiver.output()))
                .and_then(|()| cursor::before_frame(c, &latest, new_receiver, &cf))
                .and_then(|()| send_frame(c, &latest, moving, serving))
                .and_then(|()| listing::tell(c, windows.as_ref(), &latest, program))
                .and_then(|()| pass_input(c, &input, &latest, program))
                .and_then(|()| cursor::after_first_frame(c, &latest, new_receiver, &cf));
            check::compare(c, &latest, program);
            watch::watch(c, &latest, program);
            if serving.stats {
                // The screen's changes since the last look, for the frames sent.
                let total = latest.pictures();
                let since = c.pictures.map_or(0, |seen| total.saturating_sub(seen));
                c.pictures = Some(total);
                let changed = c.receiver.stats.changed.get_or_insert(0);
                *changed = changed.saturating_add(since as u32);
                c.receiver.stats.report(program);
            }
            if let Err(e) = served {
                c.receiver.stop_input();
                if crate::disconnect::link_cut(&*e) {
                    // The device left: a phone that slept, a page reloaded.
                    say!(program, "{}: the receiver closed the link", c.receiver.name);
                } else {
                    say!(program, "{}: {e}", c.receiver.name);
                }
                c.receiver.say_unanswered(c.receiver.output());
                gone.push(index);
            }
        }
        // Said once while sustained motion plays on a receiver's video layer.
        let used = sustained
            .then(|| connected.iter().find_map(|c| c.size))
            .flatten()
            .filter(|_| connected.iter().any(|c| c.video.playing()))
            .map(|(w, h)| Rect::new(0, 0, w, h));
        if used != video_area && serving.video.acceleration.is_some() {
            crate::video::report(used, program);
            video_area = used;
        }
        let remaining = connected.len() - gone.len();
        let max_hz = connected
            .iter()
            .enumerate()
            .filter(|(i, _)| !gone.contains(i))
            .filter_map(|(_, c)| c.receiver.display_rate)
            .max();
        latest.update_load(remaining, max_hz, serving.video.fps, pointer.visible);
        for index in gone.into_iter().rev() {
            let mut c = connected.remove(index);
            // What the receiver held down when it left is let go.
            c.receiver.release_held(&mut |release| {
                let _ = input.deliver(release);
            });
            if serving.once {
                return Ok(());
            }
            // The other parts of a split link go with its main one.
            if c.receiver.is_main() {
                let _ = left.send(());
            }
            // Named, however it left, so that the application counts it out.
            say!(
                program,
                "{}: gone; its screen stays until it comes back",
                c.receiver.name
            );
        }
    }
}

/// Sends what the receiver lacks of the screen, if flow control allows: the
/// changed area outside the video layer as updates of the screen layer, and
/// the video layer's picture.
fn send_frame(
    c: &mut Connected,
    latest: &Latest,
    mut moving: Moving,
    serving: Serving,
) -> Result<()> {
    if late::held(c, serving) {
        return Ok(());
    }
    // A monitor that took another size: the output follows first, and the
    // whole picture goes again, with no window copied from the old one.
    if let (Some(known), Some(size)) = (c.size, latest.size()) {
        if known != size {
            start_output(c, size, serving.sends_cursor)?;
            c.unsent = Changed::Everything;
            c.windows.clear();
        }
    }
    let work = Instant::now();
    let budget = c.receiver.frame_budget();
    // Without a video layer (or on desktop/shell changes kept out of video),
    // frames go whole within `pace::WITHIN` and wait for ack (`pace/whole.rs`).
    let mut whole = !c.video.can_play(&c.receiver.engine, serving.video)
        || c.exact_whole.active(c.video.showing(), work);
    let most =
        (budget as f64 * f64::from(serving.video.fps.max(1)) * pace::WITHIN.as_secs_f64()) as usize;
    c.pace.set_whole(whole.then_some(most));
    let mut large = whole && c.pace.paced(c.unsent, c.size, budget);
    if large && late::whole_waits(c) {
        return Ok(());
    }
    let pre_copied = copies::try_before_video(c, latest, &mut moving, budget)?;
    follow::follow_video(c, latest, moving, serving.video)?;
    if !whole && c.exact_whole.active(c.video.showing(), Instant::now()) {
        c.pace.set_whole(Some(most));
        (whole, large) = (true, c.pace.paced(c.unsent, c.size, budget));
    }
    let video_due = c.video.due(&c.receiver.engine);
    let idle = c.unsent == Changed::Nothing && c.pace.idle() && !video_due;
    if idle && !c.receiver.engine.has_pending() {
        // A still screen: an empty frame now and then keeps the link alive.
        if c.size.is_some() {
            c.receiver.keep_alive(c.receiver.output())?;
        }
        motion_log::idle(c, serving.program);
        return Ok(());
    }
    let (copied, mut pixels) = match pre_copied {
        Some(done) => done,
        None => {
            c.exactness.reading(latest);
            let copied = copies::copy_moved(c, latest, &latest.windows())?;
            let squeezed = c.cost.squeezed(Instant::now()) || c.receiver.link_crowded();
            c.receiver.engine.set_compact(squeezed);
            let px = match copies::copy_scrolled(c, latest, budget, &copied)? {
                copies::ScrollOutcome::Copied(px) => px,
                copies::ScrollOutcome::NotCopied | copies::ScrollOutcome::Skipped => 0,
            };
            (copied, px)
        }
    };
    let focus = focus::waiting(c, latest, budget);
    pace::look(c, latest, serving.video.steady);
    let (pace_size, video) = (first::pace_size(c), &mut c.video);
    let frame = c
        .pace
        .frame(c.unsent, pace_size, budget, focus, |r| video.outside(r));
    let (unsent, later) = (frame.now, frame.later);
    let first = frame.first.into_iter().map(Some);
    let wanted: Vec<Option<Rect>> = first
        .chain(match (unsent, frame.parts) {
            (Changed::Nothing, _) => Vec::new(),
            // The band, as the video leaves it ([`pace::Pace::frame`]).
            (_, Some(parts)) => parts.into_iter().map(Some).collect(),
            _ => {
                c.video.everything_went();
                vec![None]
            }
        })
        .collect();
    let parts = wanted.into_iter().flat_map(|area| match area {
        Some(area) => split(area, &copied).into_iter().map(Some).collect(),
        None => vec![None],
    });
    // A steady screen's exact updates stay within the link's room, and
    // leave the link to the video's frames while a video shows.
    let film = c.video.showing();
    let room = (serving.video.steady && !whole)
        .then(|| c.receiver.exact_room(budget, film))
        .flatten();
    // A copy found in exact pixels that only catch up is no scroll ([`fresh`]).
    let probed = c.receiver.engine.take_scrolled();
    let (fresh, seen) = fresh::Fresh::since(latest, c.fresh);
    let Some(went) = exact::send(c, latest, parts, (room, film, &fresh), serving.sends_cursor)?
    else {
        // GNOME has sent no picture yet.
        return Ok(());
    };
    c.fresh = seen;
    pixels += went.pixels;
    c.pace.went(went.pixels, went.left == Changed::Nothing);
    c.unsent = later.and(went.left);
    // The regions whose last exact pixels this frame carries leave the
    // video in it ([`crate::video::ReceiverVideo::leave_filled`]).
    c.video
        .leave_filled(&mut c.receiver.engine, Instant::now())?;
    let video = Instant::now();
    let video_bytes = c
        .video
        .send(&mut c.receiver.engine, |area, mask, out| match mask {
            Some(mask) => latest.read_padded_masked(area, mask, out),
            None => latest.read_padded(area, out),
        })?;
    if video_due {
        let us = video.elapsed().as_micros() as u64;
        c.receiver.stats.video.push(us);
        if let Some((convert, code)) = c.video.split.take() {
            c.receiver.stats.convert.push(convert.as_micros() as u64);
            c.receiver.stats.code.push(code.as_micros() as u64);
        }
    }
    let waited = c.waiting_since.take();
    let before = c.receiver.stats.bytes;
    let scrolled = probed || went.scrolled;
    // What a finger that moves drags: a scroll, copied, or not ([`Latest::drag_frame`]).
    latest.drag_frame(scrolled || !copied.is_empty(), pixels);
    if scrolled {
        latest.scrolled();
        c.focus.scrolled(Instant::now());
        c.motion_log.scrolled += 1;
    }
    if let Some(found) = c.receiver.engine.take_scroll_probe() {
        let log = &mut c.motion_log;
        log.probe = Some(log.probe.filter(|p| p.near >= found.near).unwrap_or(found));
    }
    let all_sent = c.unsent == Changed::Nothing && c.pace.idle();
    c.exact_whole.after_frame(whole, all_sent);
    c.receiver.set_source_limited(all_sent && !large);
    c.receiver.commit(c.receiver.output(), waited)?;
    // A frame that sent nothing (all below the video) keeps the link alive.
    c.receiver.keep_alive(c.receiver.output())?;
    c.receiver
        .stats
        .work
        .push(work.elapsed().as_micros() as u64);
    let sent = c.receiver.stats.bytes.saturating_sub(before);
    first::sent(c, sent);
    let now = Instant::now();
    let wait = waited.map_or(Duration::ZERO, |w| now.saturating_duration_since(w));
    c.cost.add(now, sent, pixels, wait);
    // Track exact-update bytes even while a video frame shares the commit so
    // `pace.per_pixel` adapts to compact desktop packing instead of staying
    // pinned at `FIRST_COST` during continuous video or small animations.
    let exact_sent = sent.saturating_sub(video_bytes);
    c.pace.coded(exact_sent, pixels);
    latest.frame_sent(sent as u64, !all_sent);
    motion_log::after_frame(c, waited, sent, video_due, serving.program);
    late::sent(c, waited, video_due, serving);
    Ok(())
}
