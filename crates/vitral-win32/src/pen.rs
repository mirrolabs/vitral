// SPDX-License-Identifier: AGPL-3.0-only
//! A pen on the desktop, as a tablet gives it: a synthetic pen device of
//! Windows (version 1809 and later), so that programs get a pen, with its
//! pressure, tilt, rotation, barrel button and eraser, not a mouse.
//!
//! The third call of this crate that takes values from a peer: a
//! receiver's pen. Its position reaches here as two integers the sender has
//! already clamped to the monitor shown; its pressure, tilts and rotation
//! as integers clamped here to the ranges Windows defines, and its buttons
//! as two flags. The pen's information is built here, in memory of this
//! program, and the system only reads it.

use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Controls::{
    CreateSyntheticPointerDevice, DestroySyntheticPointerDevice, HSYNTHETICPOINTERDEVICE,
    POINTER_FEEDBACK_DEFAULT, POINTER_TYPE_INFO, POINTER_TYPE_INFO_0,
};
use windows::Win32::UI::Input::Pointer::{
    InjectSyntheticPointerInput, POINTER_FLAGS, POINTER_FLAG_DOWN, POINTER_FLAG_INCONTACT,
    POINTER_FLAG_INRANGE, POINTER_FLAG_UP, POINTER_FLAG_UPDATE, POINTER_INFO, POINTER_PEN_INFO,
};
use windows::Win32::UI::WindowsAndMessaging::{
    PEN_FLAG_BARREL, PEN_FLAG_ERASER, PEN_FLAG_INVERTED, PEN_MASK_PRESSURE, PEN_MASK_ROTATION,
    PEN_MASK_TILT_X, PEN_MASK_TILT_Y, PT_PEN,
};

/// The strongest pressure Windows takes.
pub const MAX_PRESSURE: u32 = 1024;
/// The largest tilt, either way, in degrees.
pub const MAX_TILT: i32 = 90;
/// The largest rotation, in degrees.
pub const MAX_ROTATION: u32 = 359;

/// What the pen does in a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// It is near the screen, without touching it.
    Hover,
    /// Its tip touches.
    Down,
    /// It is still touching, moved or not.
    Move,
    /// Its tip lifts; it is still near.
    Up,
    /// It goes out of range.
    Out,
}

/// The pen at a step: at `x`, `y` on the desktop, in physical pixels;
/// pressing with `pressure` up to [`MAX_PRESSURE`]; tilted by `tilt_x` and
/// `tilt_y` degrees within ±[`MAX_TILT`]; turned by `rotation` degrees up
/// to [`MAX_ROTATION`]; with its barrel button held, or used by its eraser.
/// Values out of their ranges are brought within them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sample {
    pub x: i32,
    pub y: i32,
    pub pressure: u32,
    pub tilt_x: i32,
    pub tilt_y: i32,
    pub rotation: u32,
    pub barrel: bool,
    pub eraser: bool,
}

/// A pen of this program's own on the desktop, until dropped.
pub struct Pen(HSYNTHETICPOINTERDEVICE);

impl Pen {
    /// Makes the pen, in the thread that injects; `None` if the system
    /// refuses (before Windows 10 version 1809).
    pub fn new() -> Option<Self> {
        // SAFETY: the call takes a pointer type, a count and a mode, all
        // integers, by value, and touches no memory of this program; the
        // device it returns is destroyed once, when the pen is dropped.
        let device = unsafe { CreateSyntheticPointerDevice(PT_PEN, 1, POINTER_FEEDBACK_DEFAULT) };
        device.ok().map(Self)
    }

    /// Injects one step; false if the system refused it (a step that does
    /// not follow from the previous one, or the secure desktop).
    pub fn inject(&self, step: Step, sample: &Sample) -> bool {
        let info = [POINTER_TYPE_INFO {
            r#type: PT_PEN,
            Anonymous: POINTER_TYPE_INFO_0 {
                penInfo: info(step, sample),
            },
        }];
        // SAFETY: the device is this pen's, alive until it is dropped;
        // `info` is an array of this program's memory, of one initialized
        // pen, which the call is given with its length and only reads; it
        // is kept alive for the call.
        unsafe { InjectSyntheticPointerInput(self.0, &info) }.is_ok()
    }
}

impl Drop for Pen {
    fn drop(&mut self) {
        // SAFETY: the device was made by `Pen::new` and is destroyed only
        // here, once; the call takes the handle by value.
        unsafe { DestroySyntheticPointerDevice(self.0) }
    }
}

/// The flags of a step, as Windows wants them in sequence: in range while
/// near, in contact while touching, going down, updating, up, and out of
/// range by updating without being in range.
pub fn flags(step: Step) -> POINTER_FLAGS {
    let touching = POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT;
    match step {
        Step::Hover => POINTER_FLAG_INRANGE | POINTER_FLAG_UPDATE,
        Step::Down => POINTER_FLAG_DOWN | touching,
        Step::Move => POINTER_FLAG_UPDATE | touching,
        Step::Up => POINTER_FLAG_INRANGE | POINTER_FLAG_UP,
        Step::Out => POINTER_FLAG_UPDATE,
    }
}

/// The pen's information at a step, each value within its range.
pub fn info(step: Step, sample: &Sample) -> POINTER_PEN_INFO {
    let touching = matches!(step, Step::Down | Step::Move);
    let mut pen_flags = 0;
    if sample.barrel {
        pen_flags |= PEN_FLAG_BARREL;
    }
    // Its eraser end is inverted while near, and erases while touching.
    if sample.eraser {
        pen_flags |= PEN_FLAG_INVERTED;
        if touching {
            pen_flags |= PEN_FLAG_ERASER;
        }
    }
    POINTER_PEN_INFO {
        pointerInfo: POINTER_INFO {
            pointerType: PT_PEN,
            // The device holds one pen: the first identifier.
            pointerId: 0,
            pointerFlags: flags(step),
            ptPixelLocation: POINT {
                x: sample.x,
                y: sample.y,
            },
            ..Default::default()
        },
        penFlags: pen_flags,
        penMask: PEN_MASK_PRESSURE | PEN_MASK_ROTATION | PEN_MASK_TILT_X | PEN_MASK_TILT_Y,
        pressure: if touching {
            sample.pressure.min(MAX_PRESSURE)
        } else {
            0
        },
        rotation: sample.rotation.min(MAX_ROTATION),
        tiltX: sample.tilt_x.clamp(-MAX_TILT, MAX_TILT),
        tiltY: sample.tilt_y.clamp(-MAX_TILT, MAX_TILT),
    }
}
