// SPDX-License-Identifier: AGPL-3.0-only
//! Records a monitor of a wlroots desktop (Sway, Hyprland, labwc) through the
//! screencopy protocol, in a thread of its own, into the monitor as last
//! recorded for the sender ([`Latest`]).
//!
//! Each picture is requested with `copy_with_damage`: the compositor answers
//! once something on the monitor changed, at most once a refresh, and says
//! which areas did. Shutdown stops and joins this thread cleanly before any
//! virtual output is removed so compositors such as Hyprland never hang.
//! Transient frame failures caused by live display reconfiguration restart
//! screencopy automatically while the output still exists.

use std::fs::File;
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::fs::{memfd_create, MemfdFlags};
use vitral_proto::Rect;
use vitral_sender::screen::pixels::{self, update, update_bgra};
use vitral_sender::screen::Latest;
use wayland_client::protocol::{wl_buffer, wl_output, wl_registry, wl_shm, wl_shm_pool};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};
use wayland_protocols_wlr::screencopy::v1::client::{
    zwlr_screencopy_frame_v1::{self, Flags, ZwlrScreencopyFrameV1},
    zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1,
};

use super::ipc::Compositor;
use super::outputs::{find_output, Outputs};
use super::Result;

/// How long a new monitor has to show up.
const APPEARS_WITHIN: Duration = Duration::from_secs(5);
/// Maximum poll wait while dispatching Wayland events so stop requests finish promptly.
const POLL_TIMEOUT: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 50_000_000,
};
/// Delay before re-binding an output after a live display reconfiguration.
const REBIND_DELAY: Duration = Duration::from_millis(150);

/// Running screencopy capture handle; dropping it stops and joins the thread.
pub struct Capture {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Capture {
    /// Signals the capture loop to stop and waits for it to release Wayland
    /// buffers and exit before the compositor removes the virtual output.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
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

/// Starts recording the monitor `output` of `compositor` into `latest`.
pub fn start(compositor: Compositor, output: String, latest: Arc<Latest>) -> Capture {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let thread = thread::spawn(move || {
        if let Err(e) = run(&compositor, &output, &latest, &flag) {
            say!("recording {output}: {e}");
        }
        if !flag.load(Ordering::Acquire) {
            latest.close();
        }
    });
    Capture {
        stop,
        thread: Some(thread),
    }
}

#[derive(Default)]
struct Frame {
    buffer: Option<(wl_shm::Format, u32, u32, u32)>,
    listed: bool,
    flipped: bool,
    damage: Vec<Rect>,
    ready: bool,
    failed: bool,
}

struct State {
    frame: Frame,
}

struct Shared {
    file: File,
    pool: wl_shm_pool::WlShmPool,
    buffer: wl_buffer::WlBuffer,
    layout: (wl_shm::Format, u32, u32, u32),
}

impl Shared {
    fn new(
        shm: &wl_shm::WlShm,
        layout: (wl_shm::Format, u32, u32, u32),
        qh: &QueueHandle<State>,
    ) -> Result<Self> {
        let (format, width, height, stride) = layout;
        let size = u64::from(stride) * u64::from(height);
        let file = File::from(memfd_create("vitral-screen", MemfdFlags::CLOEXEC)?);
        file.set_len(size)?;
        let pool = shm.create_pool(file.as_fd(), i32::try_from(size)?, qh, ());
        let buffer = pool.create_buffer(
            0,
            i32::try_from(width)?,
            i32::try_from(height)?,
            i32::try_from(stride)?,
            format,
            qh,
            (),
        );
        Ok(Self {
            file,
            pool,
            buffer,
            layout,
        })
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        self.buffer.destroy();
        self.pool.destroy();
    }
}

fn should_stop(stop: &AtomicBool, latest: &Latest) -> bool {
    stop.load(Ordering::Acquire) || latest.is_closed()
}

/// Dispatches Wayland events until `done(state)` holds or shutdown is requested.
/// Returns `Ok(false)` when stopped early.
fn dispatch_until(
    connection: &Connection,
    queue: &mut EventQueue<State>,
    state: &mut State,
    stop: &AtomicBool,
    latest: &Latest,
    done: impl Fn(&State) -> bool,
) -> Result<bool> {
    while !done(state) {
        if should_stop(stop, latest) {
            return Ok(false);
        }
        queue.dispatch_pending(state)?;
        if done(state) {
            return Ok(true);
        }
        connection.flush()?;
        if let Some(guard) = queue.prepare_read() {
            let ready = {
                let fd = guard.connection_fd();
                let mut fds = [PollFd::new(&fd, PollFlags::IN)];
                poll(&mut fds, Some(&POLL_TIMEOUT))?
            };
            if ready > 0 {
                let _ = guard.read();
            }
        }
        queue.dispatch_pending(state)?;
    }
    Ok(true)
}

fn run(compositor: &Compositor, output: &str, latest: &Latest, stop: &AtomicBool) -> Result<()> {
    loop {
        if should_stop(stop, latest) {
            return Ok(());
        }
        match run_once(compositor, output, latest, stop)? {
            LoopOutcome::Stopped => return Ok(()),
            LoopOutcome::Restart => {
                if should_stop(stop, latest) {
                    return Ok(());
                }
                let still_present = compositor
                    .outputs()
                    .is_ok_and(|list| list.iter().any(|o| o.name == output));
                if !still_present {
                    return Ok(());
                }
                say!("{output} reconfigured during capture; restarting screencopy");
                thread::sleep(REBIND_DELAY);
            }
        }
    }
}

enum LoopOutcome {
    Stopped,
    Restart,
}

fn run_once(
    compositor: &Compositor,
    output: &str,
    latest: &Latest,
    stop: &AtomicBool,
) -> Result<LoopOutcome> {
    let started = Instant::now();
    let (connection, globals, wl_output) = loop {
        if should_stop(stop, latest) {
            return Ok(LoopOutcome::Stopped);
        }
        let connection = Connection::connect_to_env()?;
        let mut outputs = Outputs::bind(&connection)?;
        if let Some(found) = find_output(&mut outputs, output)? {
            break (connection, outputs, found);
        }
        if started.elapsed() > APPEARS_WITHIN {
            return Err(format!("the compositor shows no monitor {output}").into());
        }
        thread::sleep(Duration::from_millis(100));
    };
    let mut queue: EventQueue<State> = connection.new_event_queue();
    let qh = queue.handle();
    let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ())?;
    let manager: ZwlrScreencopyManagerV1 = globals.bind(&qh, 2..=3, ()).map_err(|_| {
        "the compositor offers no screencopy (zwlr_screencopy_manager_v1, version 2)"
    })?;
    let mut state = State {
        frame: Frame::default(),
    };
    let mut shared: Option<Shared> = None;
    let mut bytes: Vec<u8> = Vec::new();
    let outcome = loop {
        if should_stop(stop, latest) {
            break LoopOutcome::Stopped;
        }
        state.frame = Frame::default();
        let frame = manager.capture_output(1, &wl_output, &qh, ());
        let version = frame.version();
        let got_buf = dispatch_until(&connection, &mut queue, &mut state, stop, latest, |s| {
            s.frame.failed || (s.frame.buffer.is_some() && (s.frame.listed || version < 3))
        })?;
        if !got_buf {
            frame.destroy();
            break LoopOutcome::Stopped;
        }
        if state.frame.failed {
            frame.destroy();
            break LoopOutcome::Restart;
        }
        let layout = state.frame.buffer.ok_or("no buffer")?;
        let fresh = shared.as_ref().is_none_or(|s| s.layout != layout);
        if fresh {
            shared = Some(Shared::new(&shm, layout, &qh)?);
            bytes = vec![0; layout.3 as usize * layout.2 as usize];
        }
        let target = shared.as_ref().ok_or("no buffer")?;
        frame.copy_with_damage(&target.buffer);
        let got_frame = dispatch_until(&connection, &mut queue, &mut state, stop, latest, |s| {
            s.frame.ready || s.frame.failed
        })?;
        frame.destroy();
        if !got_frame {
            break LoopOutcome::Stopped;
        }
        if state.frame.failed {
            break LoopOutcome::Restart;
        }
        let arrived = Instant::now();
        let (format, width, height, stride) = layout;
        let rows = if fresh || state.frame.flipped {
            vec![(0, height)]
        } else {
            changed_rows(&state.frame.damage, height)
        };
        for (top, bottom) in rows {
            let (start, end) = (
                top as usize * stride as usize,
                bottom as usize * stride as usize,
            );
            target
                .file
                .read_exact_at(&mut bytes[start..end], start as u64)?;
        }
        if state.frame.flipped {
            flip(&mut bytes, stride as usize);
        }
        let is_bgra = match format {
            wl_shm::Format::Argb8888 | wl_shm::Format::Xrgb8888 => true,
            wl_shm::Format::Abgr8888 | wl_shm::Format::Xbgr8888 => false,
            other => return Err(format!("unknown picture format {other:?}").into()),
        };
        let layout = (width as usize, 0, stride as usize);
        if let Ok(windows) = compositor.windows(output) {
            latest.set_windows(windows);
        }
        latest.record_with((width, height), arrived, |screen, changed| {
            if is_bgra {
                update_bgra(&bytes, layout, screen, changed)
            } else {
                update(&bytes, layout, screen, changed, pixels::rgba)
            }
        });
    };
    // Release shared-memory buffers and flush destroys before returning so the
    // compositor sees zero active screencopy references when removing the output.
    drop(shared);
    wl_output.release();
    let _ = connection.flush();
    Ok(outcome)
}

/// The bands of rows that `damage` covers, merged, within `height`.
pub(super) fn changed_rows(damage: &[Rect], height: u32) -> Vec<(u32, u32)> {
    let mut bands: Vec<(u32, u32)> = damage
        .iter()
        .map(|r| (r.y.min(height), r.y.saturating_add(r.h).min(height)))
        .filter(|(top, bottom)| top < bottom)
        .collect();
    bands.sort_unstable();
    let mut merged: Vec<(u32, u32)> = Vec::with_capacity(bands.len());
    for (top, bottom) in bands {
        match merged.last_mut() {
            Some(last) if top <= last.1 => last.1 = last.1.max(bottom),
            _ => merged.push((top, bottom)),
        }
    }
    merged
}

/// Turns a picture of rows `stride` bytes long upside down.
fn flip(bytes: &mut [u8], stride: usize) {
    let rows = bytes.len() / stride.max(1);
    for row in 0..rows / 2 {
        let (top, bottom) = bytes.split_at_mut((rows - 1 - row) * stride);
        top[row * stride..(row + 1) * stride].swap_with_slice(&mut bottom[..stride]);
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwlrScreencopyFrameV1,
        event: zwlr_screencopy_frame_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_screencopy_frame_v1::Event;
        let frame = &mut state.frame;
        match event {
            Event::Buffer {
                format: WEnum::Value(format),
                width,
                height,
                stride,
            } => frame.buffer = Some((format, width, height, stride)),
            Event::BufferDone => frame.listed = true,
            Event::Flags {
                flags: WEnum::Value(flags),
            } => frame.flipped = flags.contains(Flags::YInvert),
            Event::Damage {
                x,
                y,
                width,
                height,
            } => frame.damage.push(Rect::new(x, y, width, height)),
            Event::Ready { .. } => frame.ready = true,
            Event::Failed => frame.failed = true,
            _ => {}
        }
    }
}

wayland_client::delegate_noop!(State: ignore wl_shm::WlShm);
wayland_client::delegate_noop!(State: ignore wl_buffer::WlBuffer);
wayland_client::delegate_noop!(State: wl_shm_pool::WlShmPool);
wayland_client::delegate_noop!(State: ZwlrScreencopyManagerV1);
wayland_client::delegate_noop!(State: ignore wl_output::WlOutput);
wayland_client::delegate_noop!(State: ignore wl_registry::WlRegistry);
