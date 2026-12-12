// SPDX-License-Identifier: AGPL-3.0-only
//! The receivers' pointer and keyboard on a wlroots desktop, through a
//! virtual pointer bound to the recorded monitor
//! (`zwlr_virtual_pointer_manager_v1`) and a virtual keyboard
//! (`zwp_virtual_keyboard_manager_v1`). A finger's slide scrolls as a
//! touchpad's fingers do ([`super::scroll`]), by its distance in the
//! monitor's logical pixels, which its size in the layout gives
//! (`zxdg_output_manager_v1`).
//!
//! Keys arrive as physical positions (Linux codes). The virtual keyboard
//! takes the keymap of the seat's keyboard, the user's own layout, so a key
//! types on the desktop what the same key of the user's keyboard types; a
//! seat without a keyboard gets a plain US layout.

use std::fs::File;
use std::io::Write;
use std::os::fd::{AsFd, OwnedFd};
use std::time::Instant;

use rustix::fs::{memfd_create, MemfdFlags};
use vitral_proto::{finger_scroll, Message};
use wayland_client::protocol::{wl_keyboard, wl_pointer, wl_seat};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};
use wayland_protocols::xdg::xdg_output::zv1::client::{
    zxdg_output_manager_v1::ZxdgOutputManagerV1, zxdg_output_v1, zxdg_output_v1::ZxdgOutputV1,
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
    zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};

use super::ipc::Compositor;
use super::outputs::{find_mode, Outputs};
use super::programs::Programs;
use super::scroll::{self, Scroll};
use super::Result;

/// `wl_keyboard.keymap_format.xkb_v1`.
pub(super) const XKB_V1: u32 = 1;
/// Scrolled per wheel step, in surface pixels: what libinput reports.
const STEP_PIXELS: f64 = 15.0;
/// A keymap for a seat without a keyboard; the compositor resolves the
/// includes from the system's keyboard descriptions.
const PLAIN_KEYMAP: &str = "xkb_keymap {
  xkb_keycodes { include \"evdev+aliases(qwerty)\" };
  xkb_types { include \"complete\" };
  xkb_compat { include \"complete\" };
  xkb_symbols { include \"pc+us+inet(evdev)\" };
};\n";

/// A virtual pointer and keyboard on one monitor.
pub struct Input {
    connection: Connection,
    pointer: ZwlrVirtualPointerV1,
    keyboard: Option<ZwpVirtualKeyboardV1>,
    /// The monitor's size, in pixels, which the pointer's position is in.
    size: (u32, u32),
    started: Instant,
    queue: EventQueue<Seat>,
    /// What the seat and the monitor said, kept up to date.
    seat: Seat,
    /// The monitor as the layout describes it, if the compositor does.
    _layout: Option<ZxdgOutputV1>,
    /// Where the pointer is, in the monitor's pixels.
    at: (u32, u32),
    /// The programs under the pointer, and the gain of the one a finger
    /// scrolls, from its first move until it lifts.
    programs: Programs,
    gain: Option<f64>,
}

/// What the seat said: whether it has a keyboard, and that keyboard's
/// keymap; and the monitor's size in the desktop's layout, in logical
/// pixels, once said.
#[derive(Default)]
pub struct Seat {
    keyboard: bool,
    keymap: Option<(OwnedFd, u32)>,
    logical: Option<(i32, i32)>,
}

impl Input {
    /// A pointer bound to the monitor `output` of `compositor`, of `size`,
    /// and a keyboard. The pointer's positions are in the pixels of the
    /// monitor's pictures, its mode's size where it says it: a monitor
    /// scaled is smaller than that in the desktop's layout, which `size` may
    /// be.
    pub fn new(output: &str, size: (u32, u32), compositor: Compositor) -> Result<Self> {
        let connection = Connection::connect_to_env()?;
        let mut outputs = Outputs::bind(&connection)?;
        let (monitor, mode) = find_mode(&mut outputs, output)?
            .ok_or_else(|| format!("the compositor shows no monitor {output}"))?;
        let size = mode
            .and_then(|(w, h)| Some((u32::try_from(w).ok()?, u32::try_from(h).ok()?)))
            .filter(|&(w, h)| w > 0 && h > 0)
            .unwrap_or(size);
        let mut queue: EventQueue<Seat> = connection.new_event_queue();
        let qh = queue.handle();
        let seat: wl_seat::WlSeat = outputs.bind(&qh, 1..=7, ())?;
        let pointers: ZwlrVirtualPointerManagerV1 = outputs.bind(&qh, 2..=2, ()).map_err(|_| {
            "the compositor takes no virtual pointer (zwlr_virtual_pointer_manager_v1, version 2)"
        })?;
        let pointer =
            pointers.create_virtual_pointer_with_output(Some(&seat), Some(&monitor), &qh, ());
        let layout = outputs
            .bind::<ZxdgOutputManagerV1, _, _>(&qh, 2..=3, ())
            .ok()
            .map(|manager| manager.get_xdg_output(&monitor, &qh, ()));
        let mut state = Seat::default();
        queue.roundtrip(&mut state)?;
        let keyboard = match outputs.bind::<ZwpVirtualKeyboardManagerV1, _, _>(&qh, 1..=1, ()) {
            Ok(keyboards) => {
                let keymap = seat_keymap(&seat, &mut queue, &mut state)?;
                let keyboard = keyboards.create_virtual_keyboard(&seat, &qh, ());
                let (fd, size) = match keymap {
                    Some(found) => found,
                    None => plain_keymap()?,
                };
                keyboard.keymap(XKB_V1, fd.as_fd(), size);
                Some(keyboard)
            }
            Err(_) => {
                say!("the compositor takes no virtual keyboard; keys are left out");
                None
            }
        };
        connection.flush()?;
        Ok(Self {
            connection,
            pointer,
            keyboard,
            size,
            started: Instant::now(),
            queue,
            seat: state,
            _layout: layout,
            at: (0, 0),
            programs: Programs::new(compositor, output),
            gain: None,
        })
    }

    /// The monitor's scale now: the compositor's news are read first,
    /// without waiting, as the user may have changed it.
    fn scale(&mut self) -> f64 {
        if let Some(guard) = self.queue.prepare_read() {
            // Nothing to read is no error.
            let _ = guard.read();
        }
        let _ = self.queue.dispatch_pending(&mut self.seat);
        scroll::scale(self.size, self.seat.logical)
    }

    /// Milliseconds since the devices were made, as events carry them.
    fn time(&self) -> u32 {
        self.started.elapsed().as_millis() as u32
    }

    /// Delivers one input message from a receiver; other messages are
    /// ignored.
    pub fn deliver(&mut self, msg: Message) -> Result<()> {
        let time = self.time();
        match msg {
            Message::PointerMotion { x, y, .. } => {
                let (width, height) = self.size;
                let x = x.clamp(0, width.saturating_sub(1) as i32) as u32;
                let y = y.clamp(0, height.saturating_sub(1) as i32) as u32;
                self.at = (x, y);
                self.pointer.motion_absolute(time, x, y, width, height);
                self.pointer.frame();
            }
            Message::PointerButton { button, pressed } => {
                let state = if pressed {
                    wl_pointer::ButtonState::Pressed
                } else {
                    wl_pointer::ButtonState::Released
                };
                self.pointer.button(time, button, state);
                self.pointer.frame();
            }
            Message::PointerAxis {
                horizontal,
                vertical,
            } => {
                self.pointer.axis_source(wl_pointer::AxisSource::Wheel);
                for (axis, amount) in [
                    (wl_pointer::Axis::HorizontalScroll, horizontal),
                    (wl_pointer::Axis::VerticalScroll, vertical),
                ] {
                    let (pixels, steps) = scroll(amount);
                    match steps {
                        _ if amount == 0 => {}
                        Some(steps) => self.pointer.axis_discrete(time, axis, pixels, steps),
                        None => self.pointer.axis(time, axis, pixels),
                    }
                }
                self.pointer.frame();
            }
            Message::FingerScroll { phase, .. } => {
                let scale = self.scale();
                // The program under the pointer, asked once a gesture.
                let (programs, at) = (&mut self.programs, self.at);
                let gain = if phase == finger_scroll::END {
                    self.gain.take().unwrap_or(1.0)
                } else {
                    *self.gain.get_or_insert_with(|| programs.gain_at(at, scale))
                };
                let requests = scroll::requests(&msg, scale, gain);
                if requests.is_empty() {
                    return Ok(());
                }
                for request in requests {
                    match request {
                        Scroll::By(axis, pixels) => self.pointer.axis(time, axis, pixels),
                        Scroll::Stop(axis) => self.pointer.axis_stop(time, axis),
                    }
                    // wlroots gives the source to the axis named last, so
                    // it follows each axis.
                    self.pointer.axis_source(wl_pointer::AxisSource::Finger);
                }
                self.pointer.frame();
            }
            Message::Key { key, pressed } => {
                if let Some(keyboard) = &self.keyboard {
                    keyboard.key(time, key, u32::from(pressed));
                }
            }
            _ => return Ok(()),
        }
        self.connection.flush()?;
        Ok(())
    }
}

/// A scroll of `amount` 1/120 wheel steps: the pixels it moves, and the
/// whole steps if it is made of them.
pub(super) fn scroll(amount: i32) -> (f64, Option<i32>) {
    let pixels = f64::from(amount) / 120.0 * STEP_PIXELS;
    let whole = amount % 120 == 0;
    (pixels, whole.then_some(amount / 120))
}

/// The keymap of the seat's keyboard, if it has one.
fn seat_keymap(
    seat: &wl_seat::WlSeat,
    queue: &mut EventQueue<Seat>,
    state: &mut Seat,
) -> Result<Option<(OwnedFd, u32)>> {
    if !state.keyboard {
        return Ok(None);
    }
    let keyboard = seat.get_keyboard(&queue.handle(), ());
    queue.roundtrip(state)?;
    if keyboard.version() >= 3 {
        keyboard.release();
    }
    Ok(state.keymap.take())
}

/// A plain US keymap, in memory the compositor can read.
pub(super) fn plain_keymap() -> Result<(OwnedFd, u32)> {
    let mut file = File::from(memfd_create("vitral-keymap", MemfdFlags::CLOEXEC)?);
    file.write_all(PLAIN_KEYMAP.as_bytes())?;
    file.write_all(&[0])?;
    Ok((file.into(), PLAIN_KEYMAP.len() as u32 + 1))
}

impl Dispatch<wl_seat::WlSeat, ()> for Seat {
    fn event(
        state: &mut Self,
        _: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(c),
        } = event
        {
            state.keyboard = c.contains(wl_seat::Capability::Keyboard);
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for Seat {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Keymap {
            format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1),
            fd,
            size,
        } = event
        {
            state.keymap = Some((fd, size));
        }
    }
}

impl Dispatch<ZxdgOutputV1, ()> for Seat {
    fn event(
        state: &mut Self,
        _: &ZxdgOutputV1,
        event: zxdg_output_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zxdg_output_v1::Event::LogicalSize { width, height } = event {
            state.logical = Some((width, height));
        }
    }
}

wayland_client::delegate_noop!(Seat: ignore ZxdgOutputManagerV1);
wayland_client::delegate_noop!(Seat: ignore ZwlrVirtualPointerManagerV1);
wayland_client::delegate_noop!(Seat: ignore ZwlrVirtualPointerV1);
wayland_client::delegate_noop!(Seat: ignore ZwpVirtualKeyboardManagerV1);
wayland_client::delegate_noop!(Seat: ignore ZwpVirtualKeyboardV1);

/// Played in the input thread ([`vitral_sender::played`]).
impl vitral_sender::played::Desktop for Input {
    fn play(&mut self, msg: Message) -> vitral_sender::Result<()> {
        self.deliver(msg)
    }
}
