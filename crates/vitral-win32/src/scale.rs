// SPDX-License-Identifier: AGPL-3.0-only
//! The scale Windows draws a monitor's windows and text at (Settings,
//! Display, Scale), read and set as Windows' own settings do: through
//! DisplayConfigGetDeviceInfo and DisplayConfigSetDeviceInfo, with the two
//! request types Settings uses, which Windows does not document (-3 to read,
//! -4 to set). Both count steps relative to the scale Windows recommends
//! for the monitor ([`crate::scale_steps`]).

use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, DisplayConfigSetDeviceInfo, GetDisplayConfigBufferSizes,
    QueryDisplayConfig, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_DEVICE_INFO_TYPE, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS,
};
use windows::Win32::Foundation::{ERROR_SUCCESS, LUID};

use crate::scale_steps;

/// Reads a monitor's scale: the least, current and most steps.
const GET: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(-3);
/// Sets a monitor's scale, as a step.
const SET: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(-4);

/// The answer to [`GET`], as Settings lays it out.
#[repr(C)]
struct Steps {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    least: i32,
    now: i32,
    most: i32,
}

/// The request [`SET`], as Settings lays it out.
#[repr(C)]
struct Step {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    step: i32,
}

fn header<T>(
    kind: DISPLAYCONFIG_DEVICE_INFO_TYPE,
    (adapter, id): (LUID, u32),
) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: kind,
        size: std::mem::size_of::<T>() as u32,
        adapterId: adapter,
        id,
    }
}

/// The adapter and source of the monitor `device` (as `\\.\DISPLAY5`),
/// among the active ones.
fn source(device: &str) -> Option<(LUID, u32)> {
    let (mut paths, mut modes) = (0u32, 0u32);
    // SAFETY: both out-pointers are valid locals.
    let sized =
        unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) };
    if sized != ERROR_SUCCESS {
        return None;
    }
    let mut path_info = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
    let mut mode_info = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
    // SAFETY: the arrays hold as many elements as the counts say, and the
    // counts are valid locals the call may lower.
    let queried = unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut paths,
            path_info.as_mut_ptr(),
            &mut modes,
            mode_info.as_mut_ptr(),
            None,
        )
    };
    if queried != ERROR_SUCCESS {
        return None;
    }
    path_info.truncate(paths as usize);
    path_info.iter().find_map(|path| {
        let at = (path.sourceInfo.adapterId, path.sourceInfo.id);
        let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
            header: header::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(
                DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                at,
            ),
            ..Default::default()
        };
        // SAFETY: the header starts a whole DISPLAYCONFIG_SOURCE_DEVICE_NAME
        // of the size it says, which the call fills.
        if unsafe { DisplayConfigGetDeviceInfo(&mut name.header) } != 0 {
            return None;
        }
        let end = name
            .viewGdiDeviceName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(32);
        (String::from_utf16_lossy(&name.viewGdiDeviceName[..end]) == device).then_some(at)
    })
}

/// The steps of the monitor `device`'s scale: least, current and most.
fn steps(at: (LUID, u32)) -> Option<(i32, i32, i32)> {
    let mut steps = Steps {
        header: header::<Steps>(GET, at),
        least: 0,
        now: 0,
        most: 0,
    };
    // SAFETY: the header starts a whole `Steps`, laid out as Settings
    // reads it, of the size it says, which the call fills.
    (unsafe { DisplayConfigGetDeviceInfo(&mut steps.header) } == 0).then_some((
        steps.least,
        steps.now,
        steps.most,
    ))
}

/// The scale of the monitor `device` (as `\\.\DISPLAY5`), in percent.
pub fn scale(device: &str) -> Option<u32> {
    let (least, now, _) = steps(source(device)?)?;
    scale_steps::current(least, now)
}

/// Sets the scale of the monitor `device` to `percent`, one of
/// [`scale_steps::SCALES`] that Windows allows for it; true if Windows did.
pub fn set_scale(device: &str, percent: u32) -> bool {
    let Some(at) = source(device) else {
        return false;
    };
    let Some((least, _, most)) = steps(at) else {
        return false;
    };
    let Some(step) = scale_steps::relative(percent, least, most) else {
        return false;
    };
    let request = Step {
        header: header::<Step>(SET, at),
        step,
    };
    // SAFETY: the header starts a whole `Step`, laid out as Settings
    // writes it, of the size it says, which the call only reads. The step
    // is one Windows itself said it allows.
    unsafe { DisplayConfigSetDeviceInfo(&request.header) == 0 }
}
