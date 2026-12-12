// SPDX-License-Identifier: AGPL-3.0-only
//! The receivers' pointer, fingers and keys on a KDE Plasma desktop, through
//! KWin's fake input (`org_kde_kwin_fake_input`), which places the pointer
//! and fingers in the desktop's logical coordinates. Where the recorded
//! monitor lies among them, and how large it is there, comes from
//! `zxdg_output_v1`, and is read again as it changes, as when the monitor
//! is moved or scaled in the display settings. Fingers hold touch slots
//! ([`Fingers`]): at most ten at once, whatever a receiver sends.

use std::sync::Mutex;

use vitral_proto::Message;
use vitral_sender::gnome::fingers::{Event, Fingers};
use wayland_client::{Connection, EventQueue};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;

use super::monitors::{list, Area, Monitors};
use super::Result;

/// `wl_pointer.axis`: vertical and horizontal scrolling.
const VERTICAL: u32 = 0;
const HORIZONTAL: u32 = 1;
/// Pixels scrolled by one wheel step (120), as on the other senders.
const STEP_PIXELS: f64 = 15.0;
/// `wl_pointer.button_state` and `wl_keyboard.key_state`.
const RELEASED: u32 = 0;
const PRESSED: u32 = 1;

/// Fake input on the monitor `output`, whose pictures are `size` pixels.
pub struct Input {
    connection: Connection,
    device: OrgKdeKwinFakeInput,
    output: String,
    size: (u32, u32),
    queue: Mutex<(EventQueue<Monitors>, Monitors)>,
    fingers: Mutex<Fingers>,
}

impl Input {
    /// Fake input on `output`, recorded at `size` pixels.
    pub fn new(output: &str, size: (u32, u32)) -> Result<Self> {
        let connection = Connection::connect_to_env()?;
        let (queue, monitors, globals) = list(&connection)?;
        let device: OrgKdeKwinFakeInput =
            globals.bind(&queue.handle(), 4..=5, ()).map_err(|_| {
                "KWin takes no input from this program (org_kde_kwin_fake_input, version 4): \
                 it needs the permission vitral-display's .desktop file asks for"
            })?;
        device.authenticate(
            "Vitral".into(),
            "Drives the desktop from the devices that show it".into(),
        );
        if monitors.find(output).is_none() {
            return Err(format!("KWin shows no monitor {output}").into());
        }
        connection.flush()?;
        Ok(Self {
            connection,
            device,
            output: output.to_owned(),
            size,
            queue: Mutex::new((queue, monitors)),
            fingers: Mutex::default(),
        })
    }

    /// The monitor's area as KWin last said it, after what it said since.
    fn area(&self) -> Option<Area> {
        let mut guard = self.queue.lock().ok()?;
        let (queue, monitors) = &mut *guard;
        let _ = self.connection.flush();
        if let Some(read) = queue.prepare_read() {
            // Reads what has come, without waiting.
            let _ = read.read();
        }
        let _ = queue.dispatch_pending(monitors);
        monitors.find(&self.output).cloned()
    }

    /// The point on the desktop of (`x`, `y`) in the monitor's pictures.
    fn place(&self, x: i32, y: i32) -> Option<(f64, f64)> {
        let area = self.area()?;
        Some(place(&area, self.size, x, y))
    }

    /// Delivers one input message from a receiver; others are ignored.
    pub fn deliver(&self, msg: Message) -> Result<()> {
        match msg {
            Message::PointerMotion { x, y, .. } => {
                if let Some((x, y)) = self.place(x, y) {
                    self.device.pointer_motion_absolute(x, y);
                }
            }
            Message::PointerButton { button, pressed } => {
                self.device.button(button, state(pressed));
            }
            Message::PointerAxis {
                horizontal,
                vertical,
            } => {
                for (axis, amount) in [(HORIZONTAL, horizontal), (VERTICAL, vertical)] {
                    if amount != 0 {
                        self.device.axis(axis, scroll(amount));
                    }
                }
            }
            Message::Key { key, pressed } => self.device.keyboard_key(key, state(pressed)),
            Message::Touch {
                id, phase, x, y, ..
            } => {
                let events = match self.fingers.lock() {
                    Ok(mut fingers) => fingers.apply(id, phase),
                    Err(_) => return Ok(()),
                };
                let at = self.place(x, y);
                self.touch(&events, at);
            }
            _ => return Ok(()),
        }
        self.connection.flush()?;
        Ok(())
    }

    /// Tells KWin of fingers touching at `at`, on the desktop, then that
    /// the frame is whole.
    fn touch(&self, events: &[Event], at: Option<(f64, f64)>) {
        for event in events {
            match (*event, at) {
                (Event::Down(slot), Some((x, y))) => self.device.touch_down(slot, x, y),
                (Event::Motion(slot), Some((x, y))) => self.device.touch_motion(slot, x, y),
                (Event::Up(slot), _) => self.device.touch_up(slot),
                _ => {}
            }
        }
        if !events.is_empty() {
            self.device.touch_frame();
        }
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        // No finger stays down on KWin's touch screen.
        let lifted = match self.fingers.lock() {
            Ok(mut fingers) => fingers.lift_all(),
            Err(_) => return,
        };
        self.touch(&lifted, None);
        let _ = self.connection.flush();
    }
}

/// Played in the input thread ([`vitral_sender::played`]).
impl vitral_sender::played::Desktop for Input {
    fn play(&mut self, msg: Message) -> vitral_sender::Result<()> {
        self.deliver(msg)
    }
}

/// A button or key pressed or released, as fake input says it.
fn state(pressed: bool) -> u32 {
    if pressed {
        PRESSED
    } else {
        RELEASED
    }
}

/// The pixels a scroll of `amount` 1/120 wheel steps moves.
fn scroll(amount: i32) -> f64 {
    f64::from(amount) / 120.0 * STEP_PIXELS
}

/// The point on the desktop of (`x`, `y`) in pictures of `size` of the
/// monitor at `area`, kept on the monitor.
pub(super) fn place(area: &Area, size: (u32, u32), x: i32, y: i32) -> (f64, f64) {
    let (w, h) = (f64::from(size.0.max(1)), f64::from(size.1.max(1)));
    let x = f64::from(x).clamp(0.0, w - 1.0);
    let y = f64::from(y).clamp(0.0, h - 1.0);
    (
        f64::from(area.x) + x * f64::from(area.w) / w,
        f64::from(area.y) + y * f64::from(area.h) / h,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_of_the_picture_lands_on_its_monitor_whatever_its_scale() {
        // A tablet's 2560x1600 pictures of a monitor at 175 %, right of a
        // 1920 wide one.
        let area = Area {
            name: "Virtual-Vitral-1".into(),
            x: 1920,
            y: 0,
            w: 1463,
            h: 914,
            ..Area::default()
        };
        let size = (2560, 1600);
        assert_eq!(place(&area, size, 0, 0), (1920.0, 0.0));
        let (x, y) = place(&area, size, 1280, 800);
        assert!((x - (1920.0 + 731.5)).abs() < 0.01 && (y - 457.0).abs() < 0.01);
        // Kept on the monitor, whatever a receiver sends.
        let (x, y) = place(&area, size, i32::MAX, i32::MIN);
        assert!(x < 1920.0 + 1463.0 && y == 0.0);
    }

    #[test]
    fn a_wheel_step_scrolls_as_on_the_other_senders() {
        assert_eq!(scroll(120), 15.0);
        assert_eq!(scroll(-60), -7.5);
        assert_eq!((state(true), state(false)), (PRESSED, RELEASED));
    }
}
