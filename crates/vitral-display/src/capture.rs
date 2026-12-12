// SPDX-License-Identifier: AGPL-3.0-only
//! Receives the recorded pictures from PipeWire, in a thread of its own, into
//! the monitor as last recorded for the sender ([`Latest`]), with the cursor
//! apart from the picture and, where Vitral's GNOME Shell extension runs,
//! where the windows are ([`Windows`]).
//!
//! Supports clean teardown before Mutter closes the screencast and automatic
//! stream reconnection when GNOME 50 / KDE display reconfigurations interrupt
//! the PipeWire stream mid-session.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use pipewire as pw;
use pw::spa;
use pw::spa::buffer::meta::{MetaCursor, MetaHeader};
use pw::spa::param::video::VideoInfoRaw;
use pw::spa::pod::Pod;
use vitral_sender::gnome::{windows::EXTENSION, Windows};
use vitral_sender::screen::{Latest, WindowRect};
use vitral_transport::log_lines;

mod cursor;
mod params;
mod pixels;

pub use cursor::arrow;
use cursor::read_cursor;
use params::{format_params, header_params, meta_params};
use pixels::convert;

/// Whether this program said that GNOME lists its windows to no program
/// without the extension.
static TOLD: AtomicBool = AtomicBool::new(false);

/// Delay before reconnecting a PipeWire stream interrupted by a live display change.
const RECONNECT_DELAY: Duration = Duration::from_millis(250);
/// Maximum consecutive reconnect retries before giving up on a vanished node.
const MAX_RETRIES: u32 = 8;
/// Interval between synchronous GNOME Shell `GetWindows` D-Bus calls while a
/// video layer is actively showing and no window is being dragged: avoids
/// blocking PipeWire capture on GNOME Shell's JS main loop 60 times a second.
const VIDEO_WINDOW_POLL: Duration = Duration::from_millis(250);
/// How long after a window position change per-frame polling stays active.
const MOVE_COOLDOWN: Duration = Duration::from_secs(1);

/// Decides whether the current captured frame should issue a synchronous
/// `GetWindows` D-Bus call to GNOME Shell.
#[derive(Default)]
struct WindowPoll {
    last_poll: Option<Instant>,
    last_moved: Option<Instant>,
    prev: Vec<WindowRect>,
}

impl WindowPoll {
    /// Polls every frame while no video layer is showing or a window recently
    /// moved; throttles to [`VIDEO_WINDOW_POLL`] during steady video playback.
    fn should_poll(&self, now: Instant, video_showing: bool) -> bool {
        if !video_showing {
            return true;
        }
        if self
            .last_moved
            .is_some_and(|at| now.saturating_duration_since(at) < MOVE_COOLDOWN)
        {
            return true;
        }
        self.last_poll
            .is_none_or(|at| now.saturating_duration_since(at) >= VIDEO_WINDOW_POLL)
    }

    /// Records the latest window rectangles, re-arming per-frame polling if any
    /// window changed position while keeping its size (a drag).
    fn observed(&mut self, now: Instant, listed: &[WindowRect]) {
        let moved = listed.iter().any(|w| {
            self.prev.iter().any(|b| {
                b.id == w.id
                    && (b.x, b.y) != (w.x, w.y)
                    && (b.width, b.height) == (w.width, w.height)
            })
        });
        if moved {
            self.last_moved = Some(now);
        }
        self.last_poll = Some(now);
        self.prev.clear();
        self.prev.extend_from_slice(listed);
    }
}

/// Running PipeWire capture handle; dropping it stops the main loop and joins
/// the capture thread cleanly before the compositor closes the screencast.
pub struct Capture {
    stop: Arc<AtomicBool>,
    quit: Arc<Mutex<Option<pw::channel::Sender<()>>>>,
    thread: Option<JoinHandle<()>>,
}

impl Capture {
    /// Signals the PipeWire loop to quit and waits for the capture thread to exit.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Ok(guard) = self.quit.lock() {
            if let Some(tx) = guard.as_ref() {
                let _ = tx.send(());
            }
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Optional capture telemetry enabled by `VITRAL_CAPTURE_STATS=1`.
struct CaptureStats {
    enabled: bool,
    since: Instant,
    callbacks: u32,
    empty: u32,
    drained: u32,
    diff_us: u64,
}

impl CaptureStats {
    fn new() -> Self {
        Self {
            enabled: std::env::var_os("VITRAL_CAPTURE_STATS").is_some(),
            since: Instant::now(),
            callbacks: 0,
            empty: 0,
            drained: 0,
            diff_us: 0,
        }
    }

    fn note_empty(&mut self) {
        if self.enabled {
            self.empty += 1;
        }
    }

    fn note(&mut self, drained: u32, diff: Duration, now: Instant) {
        if !self.enabled {
            return;
        }
        self.callbacks += 1;
        self.drained += drained;
        self.diff_us += diff.as_micros() as u64;
        let elapsed = now.saturating_duration_since(self.since);
        if elapsed >= Duration::from_secs(2) {
            let secs = elapsed.as_secs_f64().max(0.001);
            let avg_ms = (self.diff_us as f64 / f64::from(self.callbacks.max(1))) / 1000.0;
            say!(
                "capture: {:.1} pw/s ({:.1} cursor-only/s, {} drained), avg diff {:.2} ms",
                f64::from(self.callbacks) / secs,
                f64::from(self.empty) / secs,
                self.drained,
                avg_ms,
            );
            (
                self.since,
                self.callbacks,
                self.empty,
                self.drained,
                self.diff_us,
            ) = (now, 0, 0, 0, 0);
        }
    }
}

/// Takes in a picture from PipeWire into `latest`, with where the windows
/// were when it was `taken` (or are now, where that is unknown), if
/// `windows` knows.
fn record(
    latest: &Latest,
    windows: Option<&mut Windows>,
    poll: &mut WindowPoll,
    info: &VideoInfoRaw,
    bytes: &[u8],
    layout: (usize, usize),
    (arrived, taken): (Instant, Option<i64>),
) {
    let size = info.size();
    if let Some(windows) = windows {
        if poll.should_poll(arrived, latest.video_showing()) {
            let listed = windows.list((size.width, size.height), taken);
            if listed.is_none() && windows.unanswered() && !TOLD.swap(true, Ordering::Relaxed) {
                say!(
                    "{}, so a moved window is sent again; with Vitral's GNOME Shell \
                     extension ({EXTENSION}, which Vitral's application installs, or \
                     vitral-display --install-gnome-extension) the device copies it instead",
                    log_lines::GNOME_UNLISTED
                );
            }
            let rects = listed.unwrap_or_default();
            poll.observed(arrived, &rects);
            latest.set_stacked_windows(rects);
        }
    }
    latest.record_with((size.width, size.height), arrived, |screen, rows| {
        convert(info, bytes, layout, screen, rows)
    });
}

/// Starts receiving the pictures of PipeWire node `node` into `latest`,
/// returning a handle that stops capture cleanly on drop.
///
/// When `ext_cursor` is `Some` and reads `true`, the GNOME Shell extension is
/// streaming high-rate cursor positions independently, so PipeWire cursor
/// metadata only updates cursor shape bitmaps without overwriting coordinates.
pub fn start(
    node: u32,
    size: Option<(u32, u32)>,
    refresh: u32,
    latest: Arc<Latest>,
    mut windows: Option<Windows>,
    ext_cursor: Option<Arc<AtomicBool>>,
) -> Capture {
    let stop = Arc::new(AtomicBool::new(false));
    let quit: Arc<Mutex<Option<pw::channel::Sender<()>>>> = Arc::new(Mutex::new(None));
    let (flag, quit_slot) = (Arc::clone(&stop), Arc::clone(&quit));
    let thread = thread::spawn(move || {
        let mut retries = 0u32;
        while !flag.load(Ordering::Acquire) && !latest.is_closed() {
            match run_once(
                node,
                size,
                refresh,
                &latest,
                &mut windows,
                ext_cursor.as_ref(),
                &flag,
                &quit_slot,
            ) {
                Ok(StreamExit::Stopped) => break,
                Ok(StreamExit::Interrupted { had_frames }) => {
                    if flag.load(Ordering::Acquire) || latest.is_closed() {
                        break;
                    }
                    retries = if had_frames { 0 } else { retries + 1 };
                    if retries > MAX_RETRIES {
                        say!("PipeWire node {node} did not recover");
                        latest.close();
                        break;
                    }
                    say!("PipeWire stream interrupted by display change; reconnecting");
                    thread::sleep(RECONNECT_DELAY);
                }
                Err(e) => {
                    if flag.load(Ordering::Acquire) || latest.is_closed() {
                        break;
                    }
                    retries += 1;
                    if retries > MAX_RETRIES {
                        say!("PipeWire: {e}");
                        latest.close();
                        break;
                    }
                    thread::sleep(RECONNECT_DELAY);
                }
            }
        }
    });
    Capture {
        stop,
        quit,
        thread: Some(thread),
    }
}

enum StreamExit {
    Stopped,
    Interrupted { had_frames: bool },
}

#[allow(clippy::too_many_arguments)]
fn run_once(
    node: u32,
    size: Option<(u32, u32)>,
    refresh: u32,
    latest: &Arc<Latest>,
    windows: &mut Option<Windows>,
    ext_cursor: Option<&Arc<AtomicBool>>,
    stop: &Arc<AtomicBool>,
    quit_slot: &Arc<Mutex<Option<pw::channel::Sender<()>>>>,
) -> Result<StreamExit, pw::Error> {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None)?;
    let (quit_tx, quit_rx) = pw::channel::channel::<()>();
    let _quit_attached = quit_rx.attach(mainloop.loop_(), {
        let ml = mainloop.clone();
        move |_| ml.quit()
    });
    if let Ok(mut slot) = quit_slot.lock() {
        *slot = Some(quit_tx);
    }
    if stop.load(Ordering::Acquire) || latest.is_closed() {
        if let Ok(mut slot) = quit_slot.lock() {
            *slot = None;
        }
        return Ok(StreamExit::Stopped);
    }
    let context = pw::context::ContextRc::new(&mainloop, None)?;
    let core = context.connect_rc(None)?;
    let stream = pw::stream::StreamBox::new(
        &core,
        "vitral-display",
        pw::properties::properties! {
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Screen",
        },
    )?;
    let sink = Arc::clone(latest);
    let stop_flag = Arc::clone(stop);
    let interrupted = Rc::new(Cell::new(false));
    let had_frames = Rc::new(Cell::new(false));
    let interrupted_state = Rc::clone(&interrupted);
    let ml_state = mainloop.clone();
    let ml_proc = mainloop.clone();
    let had_frames_proc = Rc::clone(&had_frames);
    let local_windows = Rc::new(RefCell::new(windows.take()));
    let windows_proc = Rc::clone(&local_windows);
    let mut window_poll = WindowPoll::default();
    let mut cap_stats = CaptureStats::new();
    let ext_cursor_proc = ext_cursor.cloned();
    let _listener = stream
        .add_local_listener_with_user_data(VideoInfoRaw::default())
        .state_changed(move |_, _, old, new| {
            use pw::stream::StreamState;
            match new {
                StreamState::Error(_) => {
                    interrupted_state.set(true);
                    ml_state.quit();
                }
                StreamState::Unconnected
                    if matches!(old, StreamState::Streaming | StreamState::Paused) =>
                {
                    interrupted_state.set(true);
                    ml_state.quit();
                }
                _ => {}
            }
        })
        .param_changed(|stream, info, id, param| {
            if id != spa::param::ParamType::Format.as_raw() {
                return;
            }
            if let Some(param) = param {
                if info.parse(param).is_err() {
                    say!("PipeWire offered an unknown picture format");
                    return;
                }
                let meta = meta_params();
                let header = header_params();
                let mut pods: Vec<&Pod> = [Pod::from_bytes(&meta), Pod::from_bytes(&header)]
                    .into_iter()
                    .flatten()
                    .collect();
                if let Err(e) = stream.update_params(&mut pods) {
                    say!("PipeWire refused the metadata request: {e}");
                }
            }
        })
        .process(move |stream, info| {
            if stop_flag.load(Ordering::Acquire) || sink.is_closed() {
                ml_proc.quit();
                return;
            }
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let forward_cursor = |buf: &pw::buffer::Buffer<'_>| {
                if let Some(pointer) = buf.find_meta::<MetaCursor>().map(read_cursor) {
                    let ext_active = ext_cursor_proc
                        .as_ref()
                        .is_some_and(|flag| flag.load(Ordering::Acquire));
                    if ext_active {
                        if let Some(image) = pointer.image {
                            sink.set_cursor_image(image);
                        }
                    } else {
                        sink.point(pointer);
                    }
                }
            };
            // Deliver cursor updates before `record` and drain any queued older
            // buffers so capture processes the newest picture. The cursor
            // comes from every buffer, the newest last.
            forward_cursor(&buffer);
            let mut drained = 0u32;
            while let Some(mut newer) = stream.dequeue_buffer() {
                drained += 1;
                forward_cursor(&newer);
                if keeps_newer(has_picture(&mut buffer), has_picture(&mut newer)) {
                    buffer = newer;
                }
            }
            let arrived = Instant::now();
            let taken = buffer
                .find_meta::<MetaHeader>()
                .map(|h| h.pts())
                .filter(|&pts| pts > 0);
            let datas = buffer.datas_mut();
            let Some(data) = datas.first_mut() else {
                return;
            };
            let chunk = data.chunk();
            let layout = (chunk.offset() as usize, chunk.stride().max(0) as usize);
            if chunk.size() == 0 {
                cap_stats.note_empty();
            } else if let Some(bytes) = data.data() {
                had_frames_proc.set(true);
                let t_diff = Instant::now();
                let mut guard = windows_proc.borrow_mut();
                record(
                    &sink,
                    guard.as_mut(),
                    &mut window_poll,
                    info,
                    bytes,
                    layout,
                    (arrived, taken),
                );
                cap_stats.note(drained, t_diff.elapsed(), Instant::now());
            }
        })
        .register()?;
    let values = format_params(size, refresh);
    let pod = Pod::from_bytes(&values).ok_or(pw::Error::CreationFailed)?;
    let mut params = [pod];
    stream.connect(
        spa::utils::Direction::Input,
        Some(node),
        pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
        &mut params,
    )?;
    mainloop.run();
    drop(_listener);
    *windows = local_windows.borrow_mut().take();
    let _ = stream.disconnect();
    if let Ok(mut slot) = quit_slot.lock() {
        *slot = None;
    }
    if stop.load(Ordering::Acquire) || latest.is_closed() {
        Ok(StreamExit::Stopped)
    } else if interrupted.get() {
        Ok(StreamExit::Interrupted {
            had_frames: had_frames.get(),
        })
    } else {
        Ok(StreamExit::Stopped)
    }
}

/// True when `buffer` carries a picture, false for a cursor-only buffer.
fn has_picture(buffer: &mut pw::buffer::Buffer<'_>) -> bool {
    buffer
        .datas_mut()
        .first_mut()
        .is_some_and(|data| data.chunk().size() > 0)
}

/// True when a drained buffer replaces the one kept: a newer picture, or any
/// newer buffer while the kept one has no picture.
fn keeps_newer(kept_has_picture: bool, newer_has_picture: bool) -> bool {
    newer_has_picture || !kept_has_picture
}

#[cfg(test)]
mod tests;
