// SPDX-License-Identifier: AGPL-3.0-only
//! Fingers on the desktop, as a touch screen gives them: Windows' touch
//! injection, so that programs get touches, not a mouse (scrolling with
//! their own inertia, zoom with two fingers, the touch keyboard).
//!
//! The second call of this crate that takes values from a peer: where a
//! receiver's fingers are. They reach here as integers the sender has
//! already clamped to the monitor shown, under identifiers the sender gives
//! (below [`MOST`]), never the receiver's; the contacts are built here, in
//! memory of this program, and the system only reads them.

use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::UI::Input::Pointer::{
    InitializeTouchInjection, InjectTouchInput, POINTER_FLAGS, POINTER_FLAG_CANCELED,
    POINTER_FLAG_DOWN, POINTER_FLAG_INCONTACT, POINTER_FLAG_INRANGE, POINTER_FLAG_UP,
    POINTER_FLAG_UPDATE, POINTER_INFO, POINTER_TOUCH_INFO, TOUCH_FEEDBACK_DEFAULT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    PT_TOUCH, TOUCH_MASK_CONTACTAREA, TOUCH_MASK_PRESSURE,
};

/// The most fingers at once.
pub const MOST: u32 = 10;
/// The least and the most half of a finger's contact, in pixels.
const HALF: (i32, i32) = (2, 40);
/// A finger's pressure, of the 1024 Windows counts: a light touch, as a
/// touch screen that measures it reports. Without one, programs read 0, as
/// for a contact that does not press.
const PRESSURE: u32 = 512;
/// What `GetLastError` says when two frames come too close together: the
/// same frame is to be injected again.
pub const NOT_READY: u32 = 21;

/// What a finger does in a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// It touches.
    Down,
    /// It is still touching, moved or not.
    Held,
    /// It lifts.
    Up,
    /// It is taken away: what it did does not take effect.
    Cancel,
}

/// A finger in a frame: `id` below [`MOST`], at `x`, `y` on the desktop, in
/// physical pixels, touching an area `size` pixels across (0 when unknown).
/// Windows aims a touch at the control under that area, so the area's size
/// helps a finger hit a thin target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Contact {
    pub id: u32,
    pub x: i32,
    pub y: i32,
    pub size: u32,
    pub phase: Phase,
}

/// Touches injected into the desktop.
pub struct Touch(());

impl Touch {
    /// Readies touch injection, in the thread that injects; `None` if the
    /// system refuses it (before Windows 8).
    pub fn new() -> Option<Self> {
        // SAFETY: the call takes two integers by value and touches no memory
        // of this program.
        unsafe { InitializeTouchInjection(MOST, TOUCH_FEEDBACK_DEFAULT) }.ok()?;
        Some(Self(()))
    }

    /// Re-initializes Windows touch injection after a rejected frame (such as
    /// a display topology change, secure desktop switch, or mouse-to-touch
    /// modality lock); returns true if Windows accepted initialization.
    pub fn reinitialize(&mut self) -> bool {
        // SAFETY: the call takes two integers by value and touches no memory
        // of this program.
        unsafe { InitializeTouchInjection(MOST, TOUCH_FEEDBACK_DEFAULT) }.is_ok()
    }

    /// Injects one frame: every finger touching, each with what it does
    /// now; the system's error code (`GetLastError`) if it refused it:
    /// [`NOT_READY`] for a frame too close to the last, to inject again;
    /// others for contacts that do not follow from the previous frame, or
    /// the secure desktop. Contacts past [`MOST`], or with an id not below
    /// it, are left out.
    pub fn inject(&self, contacts: &[Contact]) -> Result<(), u32> {
        let infos: Vec<POINTER_TOUCH_INFO> = contacts
            .iter()
            .filter(|c| c.id < MOST)
            .take(MOST as usize)
            .map(info)
            .collect();
        if infos.is_empty() {
            return Ok(());
        }
        // SAFETY: `infos` is a slice of this program's memory, of as many
        // initialized contacts as its length, which the call is given and
        // only reads; it is kept alive for the call.
        unsafe { InjectTouchInput(&infos) }.map_err(|e| last_error(e.code().0))
    }
}

/// The Win32 error code within an `HRESULT` made from one, else the
/// `HRESULT` as it is.
fn last_error(hresult: i32) -> u32 {
    let code = hresult as u32;
    if code & 0xFFFF_0000 == 0x8007_0000 {
        code & 0xFFFF
    } else {
        code
    }
}

fn flags(phase: Phase) -> POINTER_FLAGS {
    let touching = POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT;
    match phase {
        Phase::Down => POINTER_FLAG_DOWN | touching,
        Phase::Held => POINTER_FLAG_UPDATE | touching,
        Phase::Up => POINTER_FLAG_UP,
        Phase::Cancel => POINTER_FLAG_UP | POINTER_FLAG_CANCELED,
    }
}

fn info(contact: &Contact) -> POINTER_TOUCH_INFO {
    let (x, y) = (contact.x, contact.y);
    let half = i32::try_from(contact.size / 2)
        .unwrap_or(HALF.1)
        .clamp(HALF.0, HALF.1);
    POINTER_TOUCH_INFO {
        pointerInfo: POINTER_INFO {
            pointerType: PT_TOUCH,
            pointerId: contact.id,
            pointerFlags: flags(contact.phase),
            ptPixelLocation: POINT { x, y },
            ..Default::default()
        },
        touchMask: TOUCH_MASK_CONTACTAREA | TOUCH_MASK_PRESSURE,
        rcContact: RECT {
            left: x.saturating_sub(half),
            top: y.saturating_sub(half),
            right: x.saturating_add(half),
            bottom: y.saturating_add(half),
        },
        pressure: PRESSURE,
        ..Default::default()
    }
}
