// SPDX-License-Identifier: AGPL-3.0-only
//! Whether a mouse button of this computer is down: a click on the
//! computer itself, which most often opens or animates something, so that
//! what it opens goes as video from its first picture.

use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};

/// True while the left or the right mouse button is down.
pub fn pressed() -> bool {
    [VK_LBUTTON, VK_RBUTTON].into_iter().any(|key| {
        // SAFETY: the call takes a key code by value and touches no memory
        // of this program.
        let state = unsafe { GetAsyncKeyState(i32::from(key.0)) };
        state < 0
    })
}
