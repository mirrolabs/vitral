// SPDX-License-Identifier: AGPL-3.0-only
//! A Wayland client that draws windows, subsurfaces and popups into the
//! compositor and records the input it gets.

use std::io::Write;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::{Duration, Instant};

use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool,
    wl_subcompositor, wl_subsurface, wl_surface,
};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1, wp_cursor_shape_manager_v1,
};
use wayland_protocols::xdg::shell::client::{
    xdg_popup, xdg_positioner, xdg_surface, xdg_toplevel, xdg_wm_base,
};

use super::{start_compositor, start_receiver, Cursors, Input, Running, Shown};

#[derive(Default)]
pub(crate) struct Client {
    pub(crate) configured: bool,
    pub(crate) popup_configured: bool,
    pub(crate) popup_done: bool,
    pub(crate) pointer: Option<wl_pointer::WlPointer>,
    pub(crate) keyboard: Option<wl_keyboard::WlKeyboard>,
    /// Surface coordinates where the pointer entered.
    pub(crate) pointer_enter: Option<(f64, f64)>,
    /// Serial of the pointer's entry, needed to set its cursor.
    pub(crate) pointer_serial: Option<u32>,
    pub(crate) buttons: Vec<(u32, bool)>,
    /// Serial of the last button event, needed to start a move.
    pub(crate) button_serial: Option<u32>,
    pub(crate) keyboard_focus: bool,
    pub(crate) keys: Vec<(u32, bool)>,
}

impl Client {
    /// Dispatches events until `done` holds, or fails after a few seconds.
    pub(crate) fn pump(&mut self, queue: &mut EventQueue<Client>, done: impl Fn(&Client) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done(self) {
            assert!(Instant::now() < deadline, "expected events never arrived");
            queue.roundtrip(self).unwrap();
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Client {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Client {
    fn event(
        _: &mut Self,
        wm_base: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm_base.pong(serial);
        }
    }
}

/// `true` marks the popup's xdg_surface.
impl Dispatch<xdg_surface::XdgSurface, bool> for Client {
    fn event(
        state: &mut Self,
        surface: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        is_popup: &bool,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            surface.ack_configure(serial);
            if *is_popup {
                state.popup_configured = true;
            } else {
                state.configured = true;
            }
        }
    }
}

impl Dispatch<xdg_popup::XdgPopup, ()> for Client {
    fn event(
        state: &mut Self,
        _: &xdg_popup::XdgPopup,
        event: xdg_popup::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_popup::Event::PopupDone = event {
            state.popup_done = true;
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for Client {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(caps),
        } = event
        {
            if caps.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                state.pointer = Some(seat.get_pointer(qh, ()));
            }
            if caps.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
                state.keyboard = Some(seat.get_keyboard(qh, ()));
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for Client {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                serial,
                surface_x,
                surface_y,
                ..
            } => {
                state.pointer_enter = Some((surface_x, surface_y));
                state.pointer_serial = Some(serial);
            }
            wl_pointer::Event::Button {
                serial,
                button,
                state: WEnum::Value(s),
                ..
            } => {
                state.button_serial = Some(serial);
                state
                    .buttons
                    .push((button, s == wl_pointer::ButtonState::Pressed));
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for Client {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Enter { .. } => state.keyboard_focus = true,
            wl_keyboard::Event::Key {
                key,
                state: WEnum::Value(s),
                ..
            } => state.keys.push((key, s == wl_keyboard::KeyState::Pressed)),
            _ => {}
        }
    }
}

macro_rules! ignore_events {
    ($($ty:ty),*) => {$(
        impl Dispatch<$ty, ()> for Client {
            fn event(
                _: &mut Self,
                _: &$ty,
                _: <$ty as wayland_client::Proxy>::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
    )*};
}

ignore_events!(
    wl_compositor::WlCompositor,
    wl_shm::WlShm,
    wl_shm_pool::WlShmPool,
    wl_buffer::WlBuffer,
    wl_surface::WlSurface,
    xdg_toplevel::XdgToplevel,
    xdg_positioner::XdgPositioner,
    wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
    wp_cursor_shape_device_v1::WpCursorShapeDeviceV1,
    wl_subcompositor::WlSubcompositor,
    wl_subsurface::WlSubsurface
);

pub(crate) fn bytes(pixels: &[u32]) -> Vec<u8> {
    pixels.iter().flat_map(|p| p.to_le_bytes()).collect()
}

/// A connected client with a configured top-level window.
pub(crate) struct Session {
    pub(crate) _compositor: Running,
    pub(crate) _runtime: tempfile::TempDir,
    pub(crate) shown: Shown,
    pub(crate) input: Input,
    pub(crate) cursors: Cursors,
    pub(crate) client: Client,
    pub(crate) queue: EventQueue<Client>,
    pub(crate) qh: QueueHandle<Client>,
    pub(crate) compositor: wl_compositor::WlCompositor,
    pub(crate) shm: wl_shm::WlShm,
    pub(crate) wm_base: xdg_wm_base::XdgWmBase,
    pub(crate) cursor_shape: wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
    pub(crate) subcompositor: wl_subcompositor::WlSubcompositor,
    pub(crate) seat: wl_seat::WlSeat,
    pub(crate) toplevel: xdg_toplevel::XdgToplevel,
    pub(crate) surface: wl_surface::WlSurface,
    pub(crate) xdg: xdg_surface::XdgSurface,
}

pub(crate) fn open_session() -> Session {
    let runtime = tempfile::tempdir().unwrap();
    let (addr, shown, input, cursors) = start_receiver();
    let (compositor_process, socket) = start_compositor(&addr, runtime.path());

    let conn = Connection::from_socket(UnixStream::connect(&socket).unwrap()).unwrap();
    let (globals, queue) = registry_queue_init::<Client>(&conn).unwrap();
    let qh = queue.handle();
    let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 4..=6, ()).unwrap();
    let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ()).unwrap();
    let wm_base: xdg_wm_base::XdgWmBase = globals.bind(&qh, 1..=5, ()).unwrap();
    let seat: wl_seat::WlSeat = globals.bind(&qh, 1..=7, ()).unwrap();
    let cursor_shape = globals.bind(&qh, 1..=1, ()).unwrap();
    let subcompositor = globals.bind(&qh, 1..=1, ()).unwrap();

    let surface = compositor.create_surface(&qh, ());
    let xdg = wm_base.get_xdg_surface(&surface, &qh, false);
    let toplevel = xdg.get_toplevel(&qh, ());
    toplevel.set_title("vitral test".into());
    surface.commit();
    let mut session = Session {
        _compositor: compositor_process,
        _runtime: runtime,
        shown,
        input,
        cursors,
        client: Client::default(),
        queue,
        qh,
        compositor,
        shm,
        wm_base,
        cursor_shape,
        subcompositor,
        seat,
        toplevel,
        surface,
        xdg,
    };
    session
        .client
        .pump(&mut session.queue, |c| c.configured && c.pointer.is_some());
    session
}

/// Creates one buffer of `w` x `h` pixels per entry of `contents`, all in one
/// shared file.
pub(crate) fn buffers(
    s: &Session,
    contents: &[Vec<u32>],
    (w, h): (u32, u32),
) -> (std::fs::File, Vec<wl_buffer::WlBuffer>) {
    let size = (w * h * 4) as usize;
    let mut file = tempfile::tempfile().unwrap();
    for pixels in contents {
        file.write_all(&bytes(pixels)).unwrap();
    }
    file.flush().unwrap();
    let pool = s
        .shm
        .create_pool(file.as_fd(), (size * contents.len()) as i32, &s.qh, ());
    let list = (0..contents.len())
        .map(|i| {
            pool.create_buffer(
                (i * size) as i32,
                w as i32,
                h as i32,
                (w * 4) as i32,
                wl_shm::Format::Xrgb8888,
                &s.qh,
                (),
            )
        })
        .collect();
    (file, list)
}
