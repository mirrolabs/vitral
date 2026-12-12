// SPDX-License-Identifier: AGPL-3.0-only
//! Wayland side of the compositor: protocol state, windows and the main loop.
//!
//! Every top-level window and every popup (menus, tooltips) becomes one Vitral
//! layer on a single output. Window contents are read from shared-memory
//! buffers when a client commits, and only the damaged area is handed to the
//! engine, which sends just the pixels that changed. Moving a window is a
//! placement, not a redraw.
//!
//! Pointer and keyboard input from the receiver, when negotiated, is delivered
//! to the window under the pointer; a click raises that window and gives it
//! the keyboard, and a click outside the open popups closes them.

use std::error::Error;
use std::process::{Child, Command};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use smithay::input::keyboard::XkbConfig;
use smithay::input::{Seat, SeatState};
use smithay::output::{Mode, Output, PhysicalProperties, Scale, Subpixel};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Display, DisplayHandle, ListeningSocket};
use smithay::utils::Transform;
use smithay::wayland::compositor::{
    with_states, with_surface_tree_upward, BufferAssignment, CompositorState, Damage,
    SurfaceAttributes, TraversalAction,
};
use smithay::wayland::cursor_shape::CursorShapeManagerState;
use smithay::wayland::output::OutputManagerState;
use smithay::wayland::selection::data_device::DataDeviceState;
use smithay::wayland::shell::xdg::XdgShellState;
use vitral_engine::{Engine, Placement};
use vitral_proto::Rect;
use vitral_sender::{ConnectedReceiver, Links};

use crate::{shm, Args};

mod handlers;
mod input;
mod receiver;
mod window;

use handlers::ClientState;
use receiver::{first_receiver, serve_receiver, start_output, FrameClock};
use window::{clip, content, root_of, Move, Window};

/// The single output the compositor exposes.
const OUTPUT: u16 = 0;
/// Layer that holds the desktop background.
const BACKGROUND: u32 = 0;
const BACKGROUND_COLOR: u32 = 0x0012_1820;

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

pub struct App {
    compositor_state: CompositorState,
    xdg_shell_state: XdgShellState,
    seat_state: SeatState<App>,
    data_device_state: DataDeviceState,
    _output_manager: OutputManagerState,
    _cursor_shape: CursorShapeManagerState,
    /// Cursor the focused client asked for, by CSS name.
    cursor: &'static str,
    width: u32,
    height: u32,
    /// Top-level windows, bottom to top, then popups.
    windows: Vec<Window>,
    destroyed: Vec<u32>,
    next_layer: u32,
    seat: Seat<App>,
    clock: Instant,
    /// A window being dragged.
    moving: Option<Move>,
}

impl App {
    fn window_mut(&mut self, surface: &WlSurface) -> Option<&mut Window> {
        self.windows.iter_mut().find(|w| w.surface() == surface)
    }

    fn time_ms(&self) -> u32 {
        self.clock.elapsed().as_millis() as u32
    }

    /// Copies a newly attached buffer and marks the window it belongs to.
    fn on_commit(&mut self, surface: &WlSurface) {
        let buffer = with_states(surface, |states| {
            let mut attrs = states.cached_state.get::<SurfaceAttributes>();
            let attrs = attrs.current();
            let buffer = attrs.buffer.take();
            let damage: Vec<Damage> = std::mem::take(&mut attrs.damage);
            (buffer, damage)
        });
        let (assignment, damage) = buffer;
        match assignment {
            Some(BufferAssignment::NewBuffer(buffer)) => {
                let contents = shm::buffer_data(&buffer).and_then(|b| {
                    let pixels = b.read_pixels().ok()?;
                    Some((b.width, b.height, pixels))
                });
                // The pixels are copied, so the client may reuse the buffer at once.
                buffer.release();
                let Some((width, height, pixels)) = contents else {
                    return;
                };
                with_states(surface, |states| {
                    let mut c = content(states);
                    let resized = (c.width, c.height) != (width, height);
                    let full = Rect::new(0, 0, width, height);
                    if resized || damage.is_empty() {
                        c.damage = vec![full];
                    } else {
                        c.damage.extend(damage.iter().filter_map(|d| {
                            let r = match d {
                                Damage::Surface(r) => (r.loc.x, r.loc.y, r.size.w, r.size.h),
                                Damage::Buffer(r) => (r.loc.x, r.loc.y, r.size.w, r.size.h),
                            };
                            clip(r, (width, height))
                        }));
                    }
                    (c.pixels, c.width, c.height) = (pixels, width, height);
                });
            }
            Some(BufferAssignment::Removed) => with_states(surface, |states| {
                let mut c = content(states);
                c.pixels.clear();
                (c.width, c.height) = (0, 0);
                c.damage.clear();
            }),
            None => {}
        }
        let root = root_of(surface);
        if let Some(window) = self.window_mut(&root) {
            window.dirty = true;
        }
    }

    /// Forgets what a receiver held, so that everything is sent again to the
    /// next one.
    fn forget_receiver(&mut self) {
        for w in &mut self.windows {
            w.layer_size = None;
            w.damage = None;
        }
        self.destroyed.clear();
        self.moving = None;
    }

    /// Hands every change since the last frame to the engine.
    fn stage_changes(&mut self, engine: &mut Engine) -> Result<()> {
        for layer in self.destroyed.drain(..) {
            engine.destroy_layer(layer)?;
        }
        for w in self.windows.iter_mut().filter(|w| w.dirty) {
            w.compose();
        }
        self.place_popups();
        engine.set_cursor_shape(self.cursor)?;
        let count = self.windows.len();
        for (index, w) in self.windows.iter_mut().enumerate() {
            if w.pixels.is_empty() {
                continue;
            }
            if w.layer_size != Some((w.width, w.height)) {
                if w.layer_size.is_some() {
                    engine.destroy_layer(w.layer)?;
                }
                engine.create_layer(w.layer, OUTPUT, w.width, w.height)?;
                w.layer_size = Some((w.width, w.height));
                w.damage = Some(Rect::new(0, 0, w.width, w.height));
            }
            if let Some(d) = w.damage.take() {
                let mut sub = Vec::with_capacity(d.area() as usize);
                for row in d.y..d.y + d.h {
                    let start = (row * w.width + d.x) as usize;
                    sub.extend_from_slice(&w.pixels[start..start + d.w as usize]);
                }
                engine.update_layer(w.layer, d, &sub)?;
            }
            // Later windows are drawn on top.
            engine.place_layer(
                w.layer,
                Placement {
                    x: w.x,
                    y: w.y,
                    z: (index as i16) - (count as i16),
                    visible: true,
                },
            )?;
        }
        Ok(())
    }

    /// Lets every client draw its next frame.
    fn send_frame_callbacks(&self, time_ms: u32) {
        for w in &self.windows {
            with_surface_tree_upward(
                w.surface(),
                (),
                |_, _, _| TraversalAction::DoChildren(()),
                |_, states, _| {
                    for callback in states
                        .cached_state
                        .get::<SurfaceAttributes>()
                        .current()
                        .frame_callbacks
                        .drain(..)
                    {
                        callback.done(time_ms);
                    }
                },
                |_, _, _| true,
            );
        }
    }
}

impl App {
    fn new(dh: &DisplayHandle, seat_state: SeatState<App>, seat: Seat<App>, args: &Args) -> Self {
        App {
            compositor_state: CompositorState::new::<App>(dh),
            xdg_shell_state: XdgShellState::new::<App>(dh),
            seat_state,
            data_device_state: DataDeviceState::new::<App>(dh),
            _output_manager: OutputManagerState::new_with_xdg_output::<App>(dh),
            _cursor_shape: CursorShapeManagerState::new::<App>(dh),
            cursor: "default",
            width: args.width,
            height: args.height,
            windows: Vec::new(),
            destroyed: Vec::new(),
            next_layer: BACKGROUND + 1,
            seat,
            clock: Instant::now(),
            moving: None,
        }
    }
}

/// The seat: one pointer and one keyboard with the given layout, through
/// which the receiver's input reaches the applications.
fn new_seat(dh: &DisplayHandle, layout: &str) -> Result<(SeatState<App>, Seat<App>)> {
    let mut seat_state = SeatState::new();
    let mut seat = seat_state.new_wl_seat(dh, "vitral");
    seat.add_pointer();
    seat.add_keyboard(
        XkbConfig {
            layout,
            ..XkbConfig::default()
        },
        400,
        30,
    )?;
    Ok((seat_state, seat))
}

/// The single output, of the receiver's size and the frame rate asked for.
fn new_output(dh: &DisplayHandle, args: &Args) -> Mode {
    let output = Output::new(
        "Vitral-1".into(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "Vitral".into(),
            model: "Remote display".into(),
        },
    );
    let mode = Mode {
        size: (args.width as i32, args.height as i32).into(),
        refresh: (args.fps * 1000) as i32,
    };
    output.create_global::<App>(dh);
    output.change_current_state(
        Some(mode),
        Some(Transform::Normal),
        Some(Scale::Integer(1)),
        Some((0, 0).into()),
    );
    output.set_preferred(mode);
    mode
}

/// Starts the application given on the command line, if any, on this
/// compositor's Wayland socket.
fn start_application(command: &[String], socket: &str) -> Result<Option<Child>> {
    let Some((program, arguments)) = command.split_first() else {
        return Ok(None);
    };
    let child = Command::new(program)
        .args(arguments)
        .env("WAYLAND_DISPLAY", socket)
        .env("GDK_BACKEND", "wayland")
        .env("QT_QPA_PLATFORM", "wayland")
        .env("MOZ_ENABLE_WAYLAND", "1")
        .env_remove("DISPLAY")
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                format!("could not start {program}: it is not installed or not in PATH")
            } else {
                format!("could not start {program}: {e}")
            }
        })?;
    Ok(Some(child))
}

/// Connects to the receiver, opens the Wayland socket and runs the
/// applications. When the receiver leaves, they keep running and the
/// compositor waits for it to come back (unless `--once` is given); it ends
/// when the application it started has exited and closed its windows.
pub fn run(args: Args) -> Result<()> {
    // The main loop looks for receivers and their messages every
    // millisecond, so it needs no waking.
    let links = Links::open("vitral-compositor", &args.link, Arc::new(|| {}))?;
    let mut connected = Some(first_receiver(&links)?);

    let mut display: Display<App> = Display::new()?;
    let mut dh = display.handle();
    let (seat_state, seat) = new_seat(&dh, &args.keyboard_layout)?;
    shm::create_global::<App>(&dh);
    let mode = new_output(&dh, &args);
    let mut state = App::new(&dh, seat_state, seat, &args);

    let listener = ListeningSocket::bind_auto("vitral", 0..32)?;
    let socket = listener
        .socket_name()
        .and_then(|s| s.to_str())
        .ok_or("socket name is not valid text")?
        .to_owned();
    eprintln!("vitral-compositor: WAYLAND_DISPLAY={socket}");
    let mut child = start_application(&args.command, &socket)?;

    let refresh = mode.refresh as u32;
    if let Some(c) = &mut connected {
        start_output(&mut c.engine, &state, refresh)?;
    }

    let clock = Instant::now();
    let mut frames = FrameClock::new(args.fps);
    let mut had_windows = false;
    loop {
        while let Some(stream) = listener.accept()? {
            dh.insert_client(stream, Arc::new(ClientState::default()))?;
        }
        display.dispatch_clients(&mut state)?;

        // The application started with the compositor exited and closed its
        // windows: nothing is left to show.
        had_windows |= !state.windows.is_empty();
        if let Some(c) = &mut child {
            if c.try_wait()?.is_some() && state.windows.is_empty() && had_windows {
                eprintln!("vitral-compositor: the application exited");
                return Ok(());
            }
        }

        if tend_receiver(
            &mut connected,
            &links,
            &mut state,
            &args,
            &mut frames,
            clock,
            refresh,
        )? {
            return Ok(());
        }
        display.flush_clients()?;
        thread::sleep(Duration::from_millis(1));
    }
}

/// Welcomes a receiver that arrived, or serves the connected one. True when
/// the compositor should end: the receiver left and `--once` was given.
fn tend_receiver(
    connected: &mut Option<ConnectedReceiver>,
    links: &Links,
    state: &mut App,
    args: &Args,
    frames: &mut FrameClock,
    clock: Instant,
    refresh: u32,
) -> Result<bool> {
    if let Some(mut newer) = links.try_next()? {
        if let Some(old) = connected.take() {
            eprintln!("vitral-compositor: another receiver takes the screen");
            old.replaced(&mut |release| state.handle_input(release));
        }
        // A new receiver knows nothing: send everything again.
        state.forget_receiver();
        start_output(&mut newer.engine, state, refresh)?;
        *connected = Some(newer);
    }
    let Some(receiver) = connected else {
        return Ok(false);
    };
    let served = serve_receiver(receiver, state, args.link.max_in_flight, frames, clock);
    if args.link.stats {
        receiver.stats.report("vitral-compositor");
    }
    let Err(e) = served else {
        return Ok(false);
    };
    if args.link.once {
        eprintln!("vitral-compositor: {e}");
        return Ok(true);
    }
    eprintln!("vitral-compositor: {e}; the applications keep running until it comes back");
    // What the receiver held down when it left is let go.
    receiver.release_held(&mut |release| state.handle_input(release));
    *connected = None;
    state.forget_receiver();
    links.want_next()?;
    Ok(false)
}
