// SPDX-License-Identifier: AGPL-3.0-only
//! The main display: the monitor with the taskbar's clock and the Start
//! menu, where new windows open. A device that extends the desktop may ask
//! for its own monitor to be it, and back (`docs/bring-windows.md`).
//!
//! Windows wants the main display's corner at the desktop's origin, so
//! every monitor moves by as much as the new main one is from it: their
//! arrangement stays as it was. The monitors are those this program lists
//! itself ([`crate::windows::monitors`]), by their device names; a device
//! names none: the sender gives the name of the device's own monitor.

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig, SetDisplayConfig,
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
    DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_SOURCE_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS, SDC_ALLOW_CHANGES, SDC_APPLY,
    SDC_USE_SUPPLIED_DISPLAY_CONFIG,
};
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, POINTL};
use windows::Win32::Graphics::Gdi::{
    ChangeDisplaySettingsExW, EnumDisplaySettingsW, CDS_NORESET, CDS_SET_PRIMARY, CDS_TYPE,
    CDS_UPDATEREGISTRY, DEVMODEW, DISP_CHANGE_SUCCESSFUL, DM_POSITION, ENUM_CURRENT_SETTINGS,
};

use crate::window_place::{primary_positions, Edges};

/// The main display's device name (`\\.\DISPLAY1`), if Windows says.
pub fn primary() -> Option<String> {
    crate::windows::monitors()
        .into_iter()
        .find(|m| m.primary)
        .map(|m| m.device)
}

/// Makes the monitor `device` the main display, the others moved with it;
/// true if Windows did. Tries Windows' CCD API (`SetDisplayConfig`) first so
/// all monitors shift atomically without detaching or writing partial state,
/// and falls back to `ChangeDisplaySettingsExW` with each monitor's current
/// `DEVMODEW` if CCD refuses.
pub fn make_primary(device: &str) -> bool {
    match make_primary_ccd(device) {
        Ok(()) => true,
        Err(ccd) => match make_primary_gdi(device) {
            Ok(()) => true,
            Err(gdi) => {
                eprintln!(
                    "vitral-windows: make_primary({device}) failed: SetDisplayConfig ({ccd}), \
                     ChangeDisplaySettingsExW ({gdi})"
                );
                false
            }
        },
    }
}

/// Atomically shifts all active source modes via CCD so `device` sits at `(0, 0)`.
fn make_primary_ccd(device: &str) -> Result<(), String> {
    let (paths, mut modes) = query_active_config()?;
    let (dx, dy) = target_source_origin(&paths, &modes, device)
        .ok_or_else(|| format!("monitor {device} not found in active display config"))?;
    if dx == 0 && dy == 0 {
        return Ok(());
    }
    for mode in &mut modes {
        if mode.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE {
            // SAFETY: `infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE` guarantees
            // the `sourceMode` union variant is initialized and active.
            let pos = unsafe { &mut mode.Anonymous.sourceMode.position };
            pos.x = pos.x.saturating_sub(dx);
            pos.y = pos.y.saturating_sub(dy);
        }
    }
    let flags = SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES;
    // SAFETY: `paths` and `modes` are valid buffers from `QueryDisplayConfig`
    // with only source-mode positions shifted relative to the target display.
    let rc = unsafe { SetDisplayConfig(Some(&paths), Some(&modes), flags) };
    if rc == ERROR_SUCCESS.0 as i32 {
        Ok(())
    } else {
        Err(format!("error {rc}"))
    }
}

/// Queries active CCD paths and modes, retrying if monitor count changes mid-call.
fn query_active_config(
) -> Result<(Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>), String> {
    for _ in 0..3 {
        let (mut path_count, mut mode_count) = (0u32, 0u32);
        // SAFETY: both out-pointers are valid locals.
        let sized = unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
        };
        if sized != ERROR_SUCCESS {
            return Err(format!("GetDisplayConfigBufferSizes error {}", sized.0));
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        // SAFETY: `paths` and `modes` hold at least `path_count` and `mode_count`
        // elements; both counts are valid locals the API updates.
        let queried = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            )
        };
        if queried == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if queried != ERROR_SUCCESS {
            return Err(format!("QueryDisplayConfig error {}", queried.0));
        }
        paths.truncate(path_count as usize);
        modes.truncate(mode_count as usize);
        return Ok((paths, modes));
    }
    Err(String::from("QueryDisplayConfig buffer changed repeatedly"))
}

/// Returns the current `(x, y)` desktop origin of `device`'s source mode.
fn target_source_origin(
    paths: &[DISPLAYCONFIG_PATH_INFO],
    modes: &[DISPLAYCONFIG_MODE_INFO],
    device: &str,
) -> Option<(i32, i32)> {
    for path in paths {
        let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                adapterId: path.sourceInfo.adapterId,
                id: path.sourceInfo.id,
            },
            ..Default::default()
        };
        // SAFETY: `name.header` starts a `DISPLAYCONFIG_SOURCE_DEVICE_NAME`
        // whose size matches `header.size`.
        if unsafe { DisplayConfigGetDeviceInfo(&mut name.header) } != 0 {
            continue;
        }
        let end = name
            .viewGdiDeviceName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(name.viewGdiDeviceName.len());
        if String::from_utf16_lossy(&name.viewGdiDeviceName[..end]) != device {
            continue;
        }
        // SAFETY: `modeInfoIdx` is a `u32` field of the active path's sourceInfo union.
        let idx = unsafe { path.sourceInfo.Anonymous.modeInfoIdx };
        if idx == u32::MAX {
            continue;
        }
        let mode = modes.get(idx as usize)?;
        if mode.infoType != DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE {
            continue;
        }
        // SAFETY: `infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE` guarantees
        // `sourceMode` is the active union member.
        let pos = unsafe { mode.Anonymous.sourceMode.position };
        return Some((pos.x, pos.y));
    }
    None
}

/// Fallback using `ChangeDisplaySettingsExW` with each monitor's full current `DEVMODEW`.
fn make_primary_gdi(device: &str) -> Result<(), String> {
    let monitors: Vec<(String, Edges)> = crate::windows::monitors()
        .into_iter()
        .map(|m| (m.device, m.bounds))
        .collect();
    let placed = primary_positions(&monitors, device)
        .ok_or_else(|| format!("monitor {device} not listed"))?;
    for (name, x, y) in placed {
        let wide = HSTRING::from(&name);
        let mut mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        // SAFETY: `wide` lives through the call and `mode` is a sized local
        // filled with the monitor's active mode so resolution/rate stay intact.
        let read = unsafe { EnumDisplaySettingsW(&wide, ENUM_CURRENT_SETTINGS, &mut mode) };
        if !read.as_bool() {
            return Err(format!("EnumDisplaySettingsW({name}) failed"));
        }
        mode.Anonymous1.Anonymous2.dmPosition = POINTL { x, y };
        mode.dmFields |= DM_POSITION;
        let mut flags = CDS_UPDATEREGISTRY | CDS_NORESET;
        if name == device {
            flags |= CDS_SET_PRIMARY;
        }
        // SAFETY: `wide` and `mode` live through the call, which stages the
        // shifted coordinates in the registry without resetting until below.
        let kept = unsafe { ChangeDisplaySettingsExW(&wide, Some(&mode), None, flags, None) };
        if kept != DISP_CHANGE_SUCCESSFUL {
            return Err(format!("stage {name} returned {}", kept.0));
        }
    }
    // SAFETY: null device and mode commits all staged monitor positions at once.
    let applied =
        unsafe { ChangeDisplaySettingsExW(PCWSTR::null(), None, None, CDS_TYPE(0), None) };
    if applied == DISP_CHANGE_SUCCESSFUL {
        Ok(())
    } else {
        Err(format!("apply returned {}", applied.0))
    }
}
