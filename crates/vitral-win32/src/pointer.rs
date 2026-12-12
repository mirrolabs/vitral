// SPDX-License-Identifier: AGPL-3.0-only
//! Places the pointer at a pixel of the whole desktop, on any monitor. The
//! system's input injection places it by the primary monitor's size, so it
//! cannot reach the others, such as a virtual monitor that extends the
//! desktop.
//!
//! The one call of this crate that takes values from a peer: the position a
//! receiver points at. It reaches here as two integers that the sender has
//! already clamped to the monitor shown, and the call reads and writes no
//! memory of this program, whatever they are.

use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;

/// Places the pointer at `x`, `y` on the desktop, in physical pixels (the
/// program is aware of each monitor's scale); false if the system refused,
/// as on its secure desktop.
pub fn place(x: i32, y: i32) -> bool {
    // SAFETY: the call takes two integers by value and touches no memory of
    // this program; any value is valid (the system clamps it to the desktop).
    unsafe { SetCursorPos(x, y) }.is_ok()
}
