// SPDX-License-Identifier: AGPL-3.0-only
//! The receiver's scrolling as calls to GNOME's remote desktop, with each
//! smooth scroll finished once it ends.
//!
//! GNOME takes a smooth scroll as steps (`NotifyPointerAxis`). The flag 1
//! of a step, finish, ends the scroll sequence, as fingers lifted from a
//! touchpad do, and programs start their kinetic scrolling then. The
//! receiver sends steps only, so a smooth scroll is finished here:
//!
//! 1. after a gap without steps ([`GAP`]), from the input thread's timeout;
//! 2. before a button, a key, a finger or a wheel step, which end it.
//!
//! The finish is a step of no length with the flag 1. A wheel step
//! (`NotifyPointerAxisDiscrete`) is no sequence and is never finished.
//! Mutter 46 and 47 drop the flag of a remote desktop's steps; programs
//! get the end of the sequence (`wl_pointer.axis_stop`) from Mutter 48.

use std::time::{Duration, Instant};

use vitral_proto::Message;

/// Time without a smooth step after which the smooth scroll is finished.
///
/// A touchpad reports every 7 to 12 ms, and a browser sends a wheel event
/// once a frame, about 16 ms, so the steps of one gesture come well within
/// it, link jitter included. GTK takes a fling's speed from the steps alone,
/// so the gap delays the fling without changing its speed, and 120 ms is
/// too short a pause to be seen.
pub const GAP: Duration = Duration::from_millis(120);

/// Pixels a smooth scroll moves per wheel step, as on the other senders.
const PIXELS_PER_STEP: f64 = 15.0;

/// The flag of `NotifyPointerAxis` that ends a scroll sequence.
pub const FINISH: u32 = 1;

/// A call to GNOME's remote desktop for scrolling.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Axis {
    /// `NotifyPointerAxisDiscrete`: `steps` wheel steps on `axis`, 0
    /// vertical and 1 horizontal.
    Discrete { axis: u32, steps: i32 },
    /// `NotifyPointerAxis` with no flag: a smooth step, in pixels.
    Smooth { dx: f64, dy: f64 },
    /// `NotifyPointerAxis` of no length with [`FINISH`]: the smooth scroll
    /// going on ends.
    Finish,
}

/// The smooth scroll going on, by the time of its last step.
#[derive(Debug, Default)]
pub struct Scroll {
    last: Option<Instant>,
}

impl Scroll {
    /// The scroll calls `msg`, played at `now`, needs before its own call.
    ///
    /// A pointer axis gets all its calls here: a step that is not a
    /// multiple of 120 is smooth, any other a wheel step. A button, a key
    /// or a finger gets the finish of the smooth scroll going on, if any.
    /// Other messages get none.
    pub fn plan(&mut self, msg: &Message, now: Instant) -> Vec<Axis> {
        match *msg {
            Message::PointerAxis {
                horizontal,
                vertical,
            } => {
                let mut calls = Vec::new();
                for (axis, v120) in [(0u32, vertical), (1u32, horizontal)] {
                    if v120 == 0 {
                        continue;
                    }
                    if v120 % 120 == 0 {
                        calls.extend(self.interrupt());
                        let steps = v120 / 120;
                        calls.push(Axis::Discrete { axis, steps });
                    } else {
                        let pixels = f64::from(v120) * PIXELS_PER_STEP / 120.0;
                        let (dx, dy) = if axis == 0 {
                            (0.0, pixels)
                        } else {
                            (pixels, 0.0)
                        };
                        self.last = Some(now);
                        calls.push(Axis::Smooth { dx, dy });
                    }
                }
                calls
            }
            Message::PointerButton { .. } | Message::Key { .. } | Message::Touch { .. } => {
                self.interrupt().into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    /// When the smooth scroll going on is finished if no step comes;
    /// `None` when none is going on.
    pub fn due(&self) -> Option<Instant> {
        self.last.map(|t| t + GAP)
    }

    /// The finish of the smooth scroll going on if its gap has passed at
    /// `now`; `None` otherwise.
    pub fn expire(&mut self, now: Instant) -> Option<Axis> {
        if self.due().is_some_and(|at| at <= now) {
            self.interrupt()
        } else {
            None
        }
    }

    /// The finish of the smooth scroll going on, which ends here; `None`
    /// when none is going on.
    pub fn interrupt(&mut self) -> Option<Axis> {
        self.last.take().map(|_| Axis::Finish)
    }
}

#[cfg(test)]
mod tests;
