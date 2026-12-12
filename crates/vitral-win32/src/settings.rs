// SPDX-License-Identifier: AGPL-3.0-only
//! The user's settings of Windows that the application follows.

use std::ffi::c_void;

use windows::core::BOOL;
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

/// True unless the user turned animation effects off (Settings,
/// Accessibility, Visual effects); true if the system cannot say.
pub fn animations() -> bool {
    let mut on = BOOL(1);
    // SAFETY: the pointer is to a valid local BOOL, which the call fills;
    // nothing else is read or written.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut on as *mut BOOL as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_err() || on.as_bool()
}
