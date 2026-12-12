// SPDX-License-Identifier: AGPL-3.0-only
//! A receiver's pen, played on the desktop as a pen of this computer's own:
//! on Windows, a synthetic pen device (`vitral_win32::pen`), so that
//! drawing programs get its pressure, tilt, rotation, barrel button and
//! eraser. Its samples are put in order by [`vitral_engine::pen::Pen`] and
//! thinned while they queue ([`vitral_engine::pen::thin`]). Elsewhere a pen
//! is not offered, and its samples do nothing.

use vitral_engine::pen::{Pen, Sample, Step};
use vitral_proto::{pen, Message};

use crate::input::Area;

/// The strongest pressure Windows takes.
#[cfg_attr(not(windows), allow(dead_code))]
const MAX_PRESSURE: u32 = 1024;

/// What a pen is played into: the desktop, or a test's record.
pub trait Inject {
    /// Plays `step` at `at`, on the desktop; false if it was refused.
    fn inject(&mut self, step: Step, at: &Sample) -> bool;
    /// Starts the pen again, after a step was refused.
    fn restart(&mut self);
}

/// The receiver's pen and where it is played.
pub struct Stylus<I: Inject> {
    order: Pen,
    into: I,
}

impl<I: Inject> Stylus<I> {
    pub fn new(into: I) -> Self {
        Self {
            order: Pen::default(),
            into,
        }
    }

    /// Plays a `Pen` message on the monitor at `area`, its position inside
    /// the monitor whatever the receiver sent. A sample that moves which the
    /// system refuses is dropped; a refused touch, lift or departure starts
    /// the pen again, out of range, so that the next touch begins anew.
    pub fn play(&mut self, msg: &Message, area: Area) {
        for (step, at) in self.order.apply(msg) {
            if self.put(step, at, area) || matches!(step, Step::Hover | Step::Move) {
                continue;
            }
            say!("input: the pen was refused; it starts again");
            self.order = Pen::default();
            self.into.restart();
            return;
        }
    }

    /// Says again where the pen touches, on the monitor at `area`, if it
    /// does: the system takes a pen not heard of for a while as gone.
    pub fn play_held(&mut self, area: Area) {
        if let Some((step @ Step::Move, at)) = self.order.last() {
            self.put(step, at, area);
        }
    }

    /// True while the pen touches.
    pub fn touches(&self) -> bool {
        self.order.touches()
    }

    /// Takes the pen away from the monitor at `area`, as when the
    /// receivers are gone.
    pub fn away(&mut self, area: Area) {
        for (step, at) in self.order.away() {
            self.put(step, at, area);
        }
    }

    fn put(&mut self, step: Step, at: Sample, area: Area) -> bool {
        let (x, y) = area.point(at.x, at.y);
        self.into.inject(step, &Sample { x, y, ..at })
    }
}

/// A pen's pressure as Windows takes it: 0 to 1024 for 0 to the protocol's
/// strongest.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn pressure(pressure: u16) -> u32 {
    let full = u32::from(pen::MAX_PRESSURE);
    (u32::from(pressure) * MAX_PRESSURE + full / 2) / full
}

/// The desktop's own pen.
#[derive(Default)]
pub struct Desktop {
    #[cfg(windows)]
    pen: Option<vitral_win32::pen::Pen>,
}

impl Desktop {
    /// Readies the desktop for a pen, in the thread that plays it.
    pub fn new() -> Self {
        Self {
            #[cfg(windows)]
            pen: vitral_win32::pen::Pen::new(),
        }
    }
}

/// True if this computer takes a pen with its pressure: Windows 10 version
/// 1809 and later, which make one for this program.
pub fn available() -> bool {
    #[cfg(windows)]
    return vitral_win32::pen::Pen::new().is_some();
    #[cfg(not(windows))]
    false
}

impl Inject for Desktop {
    #[cfg(windows)]
    fn inject(&mut self, step: Step, at: &Sample) -> bool {
        use vitral_win32::pen::{Sample as Their, Step as S};
        let Some(pen) = &self.pen else {
            return false;
        };
        let step = match step {
            Step::Hover => S::Hover,
            Step::Down => S::Down,
            Step::Move => S::Move,
            Step::Up => S::Up,
            Step::Out => S::Out,
        };
        let at = Their {
            x: at.x,
            y: at.y,
            pressure: pressure(at.pressure),
            tilt_x: i32::from(at.tilt_x),
            tilt_y: i32::from(at.tilt_y),
            rotation: u32::from(at.twist),
            barrel: at.barrel,
            eraser: at.eraser,
        };
        pen.inject(step, &at)
    }

    #[cfg(not(windows))]
    fn inject(&mut self, _: Step, _: &Sample) -> bool {
        true
    }

    #[cfg(windows)]
    fn restart(&mut self) {
        // The old device goes first, then a new one comes, out of range.
        self.pen = None;
        self.pen = vitral_win32::pen::Pen::new();
    }

    #[cfg(not(windows))]
    fn restart(&mut self) {}
}

#[cfg(test)]
mod tests;
