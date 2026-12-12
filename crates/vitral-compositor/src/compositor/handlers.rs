// SPDX-License-Identifier: AGPL-3.0-only
//! The Wayland protocol handlers: what the compositor does when clients
//! create, commit and destroy surfaces, windows and popups.

use std::os::fd::OwnedFd;

use smithay::input::pointer::CursorImageStatus;
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use smithay::reexports::wayland_server::protocol::{wl_buffer, wl_seat, wl_surface::WlSurface};
use smithay::reexports::wayland_server::Client;
use smithay::utils::Serial;
use smithay::wayland::buffer::BufferHandler;
use smithay::wayland::compositor::{
    with_states, CompositorClientState, CompositorHandler, CompositorState,
};
use smithay::wayland::output::OutputHandler;
use smithay::wayland::selection::data_device::{
    ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler,
};
use smithay::wayland::selection::SelectionHandler;
use smithay::wayland::shell::xdg::{
    PopupSurface, PositionerState, ToplevelSurface, XdgPopupSurfaceData, XdgShellHandler,
    XdgShellState, XdgToplevelSurfaceData,
};
use smithay::wayland::tablet_manager::TabletSeatHandler;
use smithay::{
    delegate_compositor, delegate_cursor_shape, delegate_data_device, delegate_output,
    delegate_seat, delegate_xdg_shell,
};

use crate::delegate_vitral_shm;

use super::window::{Kind, Move, Window};
use super::App;

impl CompositorHandler for App {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client
            .get_data::<ClientState>()
            .expect("every client is inserted with ClientState")
            .compositor_state
    }

    fn commit(&mut self, surface: &WlSurface) {
        // A new window or popup gets its first configure in answer to its
        // first commit.
        if let Some(window) = self.window_mut(surface) {
            let sent = with_states(surface, |states| {
                let data = &states.data_map;
                data.get::<XdgToplevelSurfaceData>()
                    .and_then(|d| d.lock().ok().map(|d| d.initial_configure_sent))
                    .or_else(|| {
                        data.get::<XdgPopupSurfaceData>()
                            .and_then(|d| d.lock().ok().map(|d| d.initial_configure_sent))
                    })
                    .unwrap_or(true)
            });
            if !sent {
                match &window.kind {
                    Kind::Toplevel(t) => {
                        t.send_configure();
                    }
                    Kind::Popup { popup, .. } => {
                        let _ = popup.send_configure();
                    }
                }
            }
        }
        self.on_commit(surface);
    }
}

impl BufferHandler for App {
    fn buffer_destroyed(&mut self, _buffer: &wl_buffer::WlBuffer) {}
}

impl XdgShellHandler for App {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, toplevel: ToplevelSurface) {
        toplevel.with_pending_state(|state| {
            state.states.set(xdg_toplevel::State::Activated);
        });
        // Cascade new windows from the top-left corner, below any popup.
        let toplevels = self.windows.iter().filter(|w| !w.is_popup()).count();
        let step = 40 * (toplevels as i32 % 8);
        let window = self.new_window(Kind::Toplevel(toplevel), (48 + step, 48 + step));
        self.windows.insert(toplevels, window);
    }

    fn toplevel_destroyed(&mut self, toplevel: ToplevelSurface) {
        self.remove_window(toplevel.wl_surface());
    }

    fn new_popup(&mut self, popup: PopupSurface, positioner: PositionerState) {
        let geometry = positioner.get_geometry();
        popup.with_pending_state(|state| state.geometry = geometry);
        let Some(parent) = popup.get_parent_surface() else {
            return;
        };
        let offset = (geometry.loc.x, geometry.loc.y);
        let window = self.new_window(
            Kind::Popup {
                popup,
                parent,
                offset,
            },
            (0, 0),
        );
        self.windows.push(window);
    }

    fn popup_destroyed(&mut self, popup: PopupSurface) {
        self.remove_window(popup.wl_surface());
    }

    fn grab(&mut self, _surface: PopupSurface, _seat: wl_seat::WlSeat, _serial: Serial) {}

    /// The client asks to be moved, usually because its title bar was
    /// pressed: the window follows the pointer until the button is released.
    fn move_request(&mut self, surface: ToplevelSurface, _seat: wl_seat::WlSeat, serial: Serial) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        // Only while the button press that started it is still held.
        if !pointer.has_grab(serial) {
            return;
        }
        let at = pointer.current_location();
        let surface = surface.wl_surface().clone();
        if let Some(w) = self.window_mut(&surface) {
            let window = (w.x, w.y);
            self.moving = Some(Move {
                surface,
                pointer: (at.x, at.y),
                window,
            });
        }
    }

    fn reposition_request(&mut self, popup: PopupSurface, positioner: PositionerState, token: u32) {
        let geometry = positioner.get_geometry();
        popup.with_pending_state(|state| state.geometry = geometry);
        if let Some(w) = self.window_mut(popup.wl_surface()) {
            if let Kind::Popup { offset, .. } = &mut w.kind {
                *offset = (geometry.loc.x, geometry.loc.y);
            }
        }
        popup.send_repositioned(token);
        let _ = popup.send_configure();
    }
}

impl App {
    pub(super) fn new_window(&mut self, kind: Kind, (x, y): (i32, i32)) -> Window {
        let layer = self.next_layer;
        self.next_layer += 1;
        Window {
            kind,
            layer,
            x,
            y,
            geo_x: 0,
            geo_y: 0,
            pixels: Vec::new(),
            width: 0,
            height: 0,
            damage: None,
            layer_size: None,
            dirty: false,
            layout: Vec::new(),
        }
    }

    pub(super) fn remove_window(&mut self, surface: &WlSurface) {
        if let Some(i) = self.windows.iter().position(|w| w.surface() == surface) {
            let w = self.windows.remove(i);
            if w.layer_size.is_some() {
                self.destroyed.push(w.layer);
            }
        }
    }
}

impl SeatHandler for App {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }

    /// The focused client asked for a cursor. Named cursors are shown by the
    /// receiver; cursors a client draws itself are not sent yet, so the
    /// receiver shows its default one instead.
    fn cursor_image(&mut self, _seat: &Seat<Self>, image: CursorImageStatus) {
        self.cursor = match image {
            CursorImageStatus::Named(icon) => icon.name(),
            CursorImageStatus::Hidden => "none",
            CursorImageStatus::Surface(_) => "default",
        };
    }
}

impl TabletSeatHandler for App {}

impl SelectionHandler for App {
    type SelectionUserData = ();
}

impl DataDeviceHandler for App {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
}

impl ClientDndGrabHandler for App {}

impl ServerDndGrabHandler for App {
    fn send(&mut self, _mime_type: String, _fd: OwnedFd, _seat: Seat<Self>) {}
}

impl OutputHandler for App {}

#[derive(Default)]
pub(super) struct ClientState {
    pub(super) compositor_state: CompositorClientState,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}

delegate_compositor!(App);
delegate_xdg_shell!(App);
delegate_seat!(App);
delegate_cursor_shape!(App);
delegate_data_device!(App);
delegate_output!(App);
delegate_vitral_shm!(App);
