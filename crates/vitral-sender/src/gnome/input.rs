// SPDX-License-Identifier: AGPL-3.0-only
//! The receivers' pointer, keys and fingers, played on GNOME through the
//! remote desktop session, in the input thread ([`crate::played`]).
//!
//! The pointer and keys are sent without waiting for GNOME's answer. A
//! finger's touch, moves and lift wait for it: GNOME dates each event when
//! it handles it, so a move sent while GNOME is busy (drawing a frame)
//! would reach programs in a bunch with the moves before it, all at the
//! same time, and their fling would take the wrong speed. Waiting lets the
//! moves that come meanwhile merge into the latest, which GNOME then dates
//! when it takes it. An answer comes within a millisecond when GNOME is
//! idle; it also says when GNOME refused a finger, which the log counts.
//!
//! Positions arrive in the recorded monitor's pixels. GNOME divides those
//! of a mirrored monitor by its scale, but adds those of a monitor added
//! for a device to its place as they are (Mutter 46 to 49): those are
//! divided here by the scale the display configuration gives it.
//!
//! Scrolling goes through [`Scroll`], which finishes each smooth scroll.

use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use vitral_proto::Message;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::OwnedObjectPath;

use super::fingers::{Event, Fingers};
use super::scroll::{Axis, Scroll, FINISH};
use crate::played::Desktop;
use crate::Result;

/// How long programs take to start taking touches once GNOME made its
/// touch screen.
const TOUCH_SHOWN_WITHIN: Duration = Duration::from_millis(150);
/// How long the scale of a monitor added for a device is taken as known.
const SCALE_READ_EVERY: Duration = Duration::from_secs(2);

/// GNOME's remote desktop session, as the input thread drives it.
pub(super) struct Remote {
    pub remote: Proxy<'static>,
    pub stream: OwnedObjectPath,
    /// The fingers touching GNOME's touch screen.
    pub fingers: Fingers,
    /// Whether programs were told of the touch screen ([`Remote::touch`]).
    pub touch_shown: bool,
    pub scale: Scale,
    /// The smooth scroll going on.
    pub scroll: Scroll,
}

/// The scale positions are divided by: 1 on a mirrored monitor; on a
/// monitor added for a device, its scale, read again now and then.
pub(super) struct Scale {
    /// The display configuration, and the added monitor's connector once
    /// known; `None` on a mirrored monitor.
    pub added: Option<(Connection, Arc<OnceLock<String>>)>,
    pub factor: f64,
    pub read: Option<Instant>,
}

impl Scale {
    /// The scale now, read again if it is old.
    fn factor(&mut self) -> f64 {
        let Some((connection, connector)) = &self.added else {
            return 1.0;
        };
        let now = Instant::now();
        let fresh = self
            .read
            .is_some_and(|t| now.saturating_duration_since(t) < SCALE_READ_EVERY);
        if let (false, Some(connector)) = (fresh, connector.get()) {
            self.read = Some(now);
            if let Ok(Some(factor)) = super::placement::scale_of(connection, connector) {
                self.factor = factor;
            }
        }
        self.factor
    }
}

impl Desktop for Remote {
    fn play(&mut self, msg: Message) -> Result<()> {
        let at = |scale: &mut Scale, x: i32, y: i32| {
            let s = scale.factor();
            (f64::from(x) / s, f64::from(y) / s)
        };
        for call in self.scroll.plan(&msg, Instant::now()) {
            self.axis(call)?;
        }
        match msg {
            Message::PointerMotion { x, y, .. } => {
                let (x, y) = at(&mut self.scale, x, y);
                let stream = self.stream.as_str();
                Ok(self
                    .remote
                    .call_noreply("NotifyPointerMotionAbsolute", &(stream, x, y))?)
            }
            Message::PointerButton { button, pressed } => {
                let button = i32::try_from(button).map_err(|_| "button code out of range")?;
                Ok(self
                    .remote
                    .call_noreply("NotifyPointerButton", &(button, pressed))?)
            }
            Message::Key { key, pressed } => Ok(self
                .remote
                .call_noreply("NotifyKeyboardKeycode", &(key, pressed))?),
            Message::Touch {
                id, phase, x, y, ..
            } => {
                let (x, y) = at(&mut self.scale, x, y);
                self.touch(id, phase, x, y)
            }
            _ => Ok(()),
        }
    }

    fn due(&self) -> Option<Instant> {
        self.scroll.due()
    }

    fn tick(&mut self, now: Instant) -> Result<()> {
        match self.scroll.expire(now) {
            Some(call) => self.axis(call),
            None => Ok(()),
        }
    }
}

impl Remote {
    /// Sends one scroll call to GNOME.
    fn axis(&self, call: Axis) -> Result<()> {
        match call {
            Axis::Discrete { axis, steps } => self
                .remote
                .call_noreply("NotifyPointerAxisDiscrete", &(axis, steps))?,
            Axis::Smooth { dx, dy } => self
                .remote
                .call_noreply("NotifyPointerAxis", &(dx, dy, 0u32))?,
            Axis::Finish => self
                .remote
                .call_noreply("NotifyPointerAxis", &(0.0f64, 0.0f64, FINISH))?,
        }
        Ok(())
    }

    /// A finger `id` doing `phase` at (`x`, `y`) in GNOME's coordinates for
    /// the stream, on GNOME's touch screen: its programs get touches, with
    /// their own scrolling and gestures, and its on-screen keyboard.
    fn touch(&mut self, id: u32, phase: u8, x: f64, y: f64) -> Result<()> {
        let events = self.fingers.apply(id, phase);
        // GNOME makes its touch screen on the first finger, and tells
        // programs of it only then: they take touches from the next one, and
        // missed the first. That first finger touches and lifts once, where
        // no program takes it yet, and touches again once they do.
        if let Some(&Event::Down(slot)) = events.first() {
            if !self.touch_shown {
                self.touch_shown = true;
                self.notify(&[Event::Down(slot), Event::Up(slot)], x, y)?;
                std::thread::sleep(TOUCH_SHOWN_WITHIN);
            }
        }
        self.notify(&events, x, y)
    }

    /// Tells GNOME of `events` at (`x`, `y`), each once GNOME took the one
    /// before.
    pub fn notify(&self, events: &[Event], x: f64, y: f64) -> Result<()> {
        let stream = self.stream.as_str();
        for event in events {
            match *event {
                Event::Down(slot) => self
                    .remote
                    .call_method("NotifyTouchDown", &(stream, slot, x, y))?,
                Event::Motion(slot) => self
                    .remote
                    .call_method("NotifyTouchMotion", &(stream, slot, x, y))?,
                Event::Up(slot) => self.remote.call_method("NotifyTouchUp", &(slot,))?,
            };
        }
        Ok(())
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        // No scroll stays going on, and no finger stays down on GNOME's
        // touch screen.
        if let Some(call) = self.scroll.interrupt() {
            let _ = self.axis(call);
        }
        let lifted = self.fingers.lift_all();
        let _ = self.notify(&lifted, 0.0, 0.0);
    }
}
