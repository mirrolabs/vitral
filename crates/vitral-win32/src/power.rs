// SPDX-License-Identifier: AGPL-3.0-only
//! The computer's AC line status (`GetSystemPowerStatus`), as Windows
//! reports it: 0 on battery, 1 plugged in, 255 unknown. The application's
//! automatic choice of graphics card reads it (`vitral-app`'s `auto_card`),
//! where each value is interpreted and tested on every system.

use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

/// The AC line status as Windows reports it, or `None` if the call fails.
pub fn ac_line_status() -> Option<u8> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: `status` is a valid local `SYSTEM_POWER_STATUS` out-parameter.
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    Some(status.ACLineStatus)
}
