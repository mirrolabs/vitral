// SPDX-License-Identifier: AGPL-3.0-only
//! The window: white, full screen, in shared memory; and its seat's touch
//! and pointer, whose events are printed.

use std::fs::File;
use std::io::{self, Write};
use std::os::fd::AsFd;

use rustix::fs::{memfd_create, MemfdFlags};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
    wl_touch,
};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The size drawn before the compositor says the screen's.
const FIRST_SIZE: (i32, i32) = (1280, 720);

#[derive(Default)]
struct State {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    surface: Option<wl_surface::WlSurface>,
    touch: Option<wl_touch::WlTouch>,
    pointer: Option<wl_pointer::WlPointer>,
    size: (i32, i32),
    closed: bool,
}

/// Shows the window and prints its events until it is closed.
pub fn run() -> Result<()> {
    let connection = Connection::connect_to_env()?;
    let mut queue = connection.new_event_queue();
    let qh = queue.handle();
    connection.display().get_registry(&qh, ());
    let mut state = State::default();
    queue.roundtrip(&mut state)?;
    let (Some(compositor), Some(wm)) = (&state.compositor, &state.wm) else {
        return Err("the compositor offers no wl_compositor or xdg_wm_base".into());
    };
    let surface = compositor.create_surface(&qh, ());
    let toplevel = wm.get_xdg_surface(&surface, &qh, ()).get_toplevel(&qh, ());
    toplevel.set_title("touch-log".into());
    toplevel.set_fullscreen(None);
    surface.commit();
    state.surface = Some(surface);
    while !state.closed {
        queue.blocking_dispatch(&mut state)?;
    }
    Ok(())
}

impl State {
    /// Draws the window white at its size.
    fn draw(&mut self, qh: &QueueHandle<Self>) -> Result<()> {
        let (Some(shm), Some(surface)) = (&self.shm, &self.surface) else {
            return Ok(());
        };
        let (w, h) = self.size;
        let bytes = (w * h * 4) as usize;
        let mut file = File::from(memfd_create("touch-log", MemfdFlags::CLOEXEC)?);
        file.write_all(&vec![0xff; bytes])?;
        let pool = shm.create_pool(file.as_fd(), bytes as i32, qh, ());
        let buffer = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Xrgb8888, qh, ());
        surface.attach(Some(&buffer), 0, 0);
        surface.damage_buffer(0, 0, w, h);
        surface.commit();
        pool.destroy();
        Ok(())
    }
}

fn say(line: std::fmt::Arguments<'_>) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_registry::Event::Global {
            name, interface, ..
        } = event
        else {
            return;
        };
        match interface.as_str() {
            "wl_compositor" => state.compositor = Some(registry.bind(name, 4, qh, ())),
            "wl_shm" => state.shm = Some(registry.bind(name, 1, qh, ())),
            "xdg_wm_base" => state.wm = Some(registry.bind(name, 1, qh, ())),
            "wl_seat" if state.seat.is_none() => state.seat = Some(registry.bind(name, 5, qh, ())),
            _ => {}
        }
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for State {
    fn event(
        _: &mut Self,
        wm: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for State {
    fn event(
        state: &mut Self,
        surface: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            surface.ack_configure(serial);
            if state.size.0 <= 0 || state.size.1 <= 0 {
                state.size = FIRST_SIZE;
            }
            if let Err(e) = state.draw(qh) {
                eprintln!("touch-log: {e}");
                state.closed = true;
            }
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for State {
    fn event(
        state: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure { width, height, .. } if width > 0 && height > 0 => {
                state.size = (width, height);
            }
            xdg_toplevel::Event::Close => state.closed = true,
            _ => {}
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(c),
        } = event
        else {
            return;
        };
        if c.contains(wl_seat::Capability::Touch) && state.touch.is_none() {
            state.touch = Some(seat.get_touch(qh, ()));
            say(format_args!("seat touch"));
        }
        if c.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
            state.pointer = Some(seat.get_pointer(qh, ()));
        }
    }
}

impl Dispatch<wl_touch::WlTouch, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_touch::WlTouch,
        event: wl_touch::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_touch::Event::Down { time, id, x, y, .. } => {
                say(format_args!("down {time} {id} {x:.1} {y:.1}"));
            }
            wl_touch::Event::Motion { time, id, x, y } => {
                say(format_args!("motion {time} {id} {x:.1} {y:.1}"));
            }
            wl_touch::Event::Up { time, id, .. } => say(format_args!("up {time} {id}")),
            wl_touch::Event::Frame => say(format_args!("frame")),
            wl_touch::Event::Cancel => say(format_args!("cancel")),
            _ => {}
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Motion {
                time,
                surface_x,
                surface_y,
            } => say(format_args!("pointer {time} {surface_x:.1} {surface_y:.1}")),
            wl_pointer::Event::Button {
                time,
                button,
                state,
                ..
            } => {
                let pressed = matches!(state, WEnum::Value(wl_pointer::ButtonState::Pressed));
                say(format_args!("button {time} {button} {}", u8::from(pressed)));
            }
            wl_pointer::Event::Axis {
                time,
                axis: WEnum::Value(axis),
                value,
            } => say(format_args!("axis {time} {} {value:.2}", u32::from(axis))),
            wl_pointer::Event::AxisSource {
                axis_source: WEnum::Value(source),
            } => say(format_args!("source {}", u32::from(source))),
            wl_pointer::Event::AxisStop {
                time,
                axis: WEnum::Value(axis),
            } => say(format_args!("stop {time} {}", u32::from(axis))),
            wl_pointer::Event::AxisDiscrete {
                axis: WEnum::Value(axis),
                discrete,
            } => say(format_args!("discrete {} {discrete}", u32::from(axis))),
            _ => {}
        }
    }
}

wayland_client::delegate_noop!(State: ignore wl_compositor::WlCompositor);
wayland_client::delegate_noop!(State: ignore wl_shm::WlShm);
wayland_client::delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
wayland_client::delegate_noop!(State: ignore wl_buffer::WlBuffer);
wayland_client::delegate_noop!(State: ignore wl_surface::WlSurface);
