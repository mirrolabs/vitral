// SPDX-License-Identifier: AGPL-3.0-only
//! The arrangement of the monitors, and their modes.

use windows::core::{BOOL, PCWSTR};
use windows::Win32::Devices::Display::{SetDisplayConfig, SDC_APPLY, SDC_TOPOLOGY_EXTEND};
use windows::Win32::Foundation::{LPARAM, POINTL, RECT, TRUE};
use windows::Win32::Graphics::Gdi::{
    ChangeDisplaySettingsExW, EnumDisplayDevicesW, EnumDisplayMonitors, EnumDisplaySettingsW,
    GetMonitorInfoW, CDS_NORESET, CDS_TYPE, CDS_UPDATEREGISTRY, DEVMODEW, DISPLAY_DEVICEW,
    DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, DISP_CHANGE_SUCCESSFUL, DM_DISPLAYFREQUENCY, DM_PELSHEIGHT,
    DM_PELSWIDTH, DM_POSITION, ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE, HDC, HMONITOR,
    MONITORINFO,
};

/// Asks Windows to extend the desktop over every monitor, as Windows + P,
/// Extend does: a monitor that appeared mirroring another becomes one of its
/// own. True if Windows did it.
pub fn extend_desktop() -> bool {
    // SAFETY: no arrays are passed; the flags ask for the extend topology
    // from Windows' own database.
    unsafe { SetDisplayConfig(None, None, SDC_APPLY | SDC_TOPOLOGY_EXTEND) == 0 }
}

/// The modes the monitor `device` (as `\\.\DISPLAY3`) offers: width and
/// height in pixels, once each.
pub fn modes(device: &str) -> Vec<(u32, u32)> {
    let mut found: Vec<(u32, u32)> = Vec::new();
    for (width, height, _) in modes_with_rates(device) {
        if !found.contains(&(width, height)) {
            found.push((width, height));
        }
    }
    found
}

/// The refresh rates the monitor `device` offers at `width` by `height`.
pub fn rates(device: &str, width: u32, height: u32) -> Vec<u32> {
    modes_with_rates(device)
        .into_iter()
        .filter(|&(w, h, _)| (w, h) == (width, height))
        .map(|(_, _, hz)| hz)
        .collect()
}

/// The mode the monitor `device` shows now: width, height and refresh
/// rate.
pub fn current(device: &str) -> Option<(u32, u32, u32)> {
    let mut mode = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    // SAFETY: the name lives through the call, and `mode` is a sized local
    // the call fills.
    unsafe {
        EnumDisplaySettingsW(
            &windows::core::HSTRING::from(device),
            ENUM_CURRENT_SETTINGS,
            &mut mode,
        )
    }
    .as_bool()
    .then_some((mode.dmPelsWidth, mode.dmPelsHeight, mode.dmDisplayFrequency))
}

/// Every mode the monitor `device` offers: width, height and refresh rate.
fn modes_with_rates(device: &str) -> Vec<(u32, u32, u32)> {
    let name = windows::core::HSTRING::from(device);
    let mut found: Vec<(u32, u32, u32)> = Vec::new();
    for index in 0.. {
        let mut mode = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        // SAFETY: the name lives through the call, and `mode` is a sized
        // local the call fills; past the last mode it returns false.
        if !unsafe { EnumDisplaySettingsW(&name, ENUM_DISPLAY_SETTINGS_MODE(index), &mut mode) }
            .as_bool()
        {
            break;
        }
        let size = (mode.dmPelsWidth, mode.dmPelsHeight, mode.dmDisplayFrequency);
        if !found.contains(&size) {
            found.push(size);
        }
    }
    found
}

/// Gives the monitor `device` the mode `width` by `height`, at `hz`
/// pictures a second where given, kept for the next time; true if Windows
/// did.
pub fn set_mode(device: &str, width: u32, height: u32, hz: Option<u32>) -> bool {
    let mut mode = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        dmFields: DM_PELSWIDTH | DM_PELSHEIGHT,
        dmPelsWidth: width,
        dmPelsHeight: height,
        ..Default::default()
    };
    if let Some(hz) = hz {
        mode.dmFields |= DM_DISPLAYFREQUENCY;
        mode.dmDisplayFrequency = hz;
    }
    // SAFETY: the name and the mode live through the call, which only
    // reads them.
    let changed = unsafe {
        ChangeDisplaySettingsExW(
            &windows::core::HSTRING::from(device),
            Some(&mode),
            None,
            CDS_UPDATEREGISTRY,
            None,
        )
    };
    changed == DISP_CHANGE_SUCCESSFUL
}

/// The monitors (as `\\.\DISPLAY5`) of the graphics adapter whose name
/// contains `adapter`, ignoring case, that are not part of the desktop: a
/// monitor Windows keeps disconnected, as it may a virtual one it saw
/// disconnected before.
pub fn detached(adapter: &str) -> Vec<String> {
    let wanted = adapter.to_lowercase();
    let mut found = Vec::new();
    for index in 0.. {
        let mut device = DISPLAY_DEVICEW {
            cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        // SAFETY: `device` is a sized local the call fills; past the last
        // device it returns false.
        if !unsafe { EnumDisplayDevicesW(PCWSTR::null(), index, &mut device, 0) }.as_bool() {
            break;
        }
        let name = text(&device.DeviceName);
        let attached = device.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP;
        if attached.0 == 0 && text(&device.DeviceString).to_lowercase().contains(&wanted) {
            found.push(name);
        }
    }
    found
}

/// The name of the graphics adapter of the monitor `device` (as
/// `\\.\DISPLAY5`), as the system describes it, if there is such a monitor.
pub fn adapter_of(device: &str) -> Option<String> {
    for index in 0.. {
        let mut found = DISPLAY_DEVICEW {
            cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        // SAFETY: `found` is a sized local the call fills; past the last
        // device it returns false.
        if !unsafe { EnumDisplayDevicesW(PCWSTR::null(), index, &mut found, 0) }.as_bool() {
            break;
        }
        if text(&found.DeviceName).eq_ignore_ascii_case(device) {
            return Some(text(&found.DeviceString));
        }
    }
    None
}

/// Puts the monitor `device` on the desktop at `x`, `y`, `width` by
/// `height` pixels, kept for the next time; true if Windows did.
pub fn attach(device: &str, x: i32, y: i32, width: u32, height: u32) -> bool {
    let mut mode = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        dmFields: DM_POSITION | DM_PELSWIDTH | DM_PELSHEIGHT,
        dmPelsWidth: width,
        dmPelsHeight: height,
        ..Default::default()
    };
    mode.Anonymous1.Anonymous2.dmPosition = POINTL { x, y };
    // SAFETY: the name and the mode live through the call, which only
    // reads them; the change is kept and applied by the call below.
    let kept = unsafe {
        ChangeDisplaySettingsExW(
            &windows::core::HSTRING::from(device),
            Some(&mode),
            None,
            CDS_UPDATEREGISTRY | CDS_NORESET,
            None,
        )
    };
    if kept != DISP_CHANGE_SUCCESSFUL {
        return false;
    }
    // SAFETY: no name and no mode: Windows applies the changes kept.
    let applied =
        unsafe { ChangeDisplaySettingsExW(PCWSTR::null(), None, None, CDS_TYPE(0), None) };
    applied == DISP_CHANGE_SUCCESSFUL
}

/// The rectangles `(x, y, width, height)` of every active monitor on the
/// desktop, read directly via `EnumDisplayMonitors` without EDID or
/// `QueryDisplayConfig` overhead so touch input never stalls.
pub fn monitor_rects() -> Vec<(i32, i32, u32, u32)> {
    let mut rects: Vec<(i32, i32, u32, u32)> = Vec::new();
    let data = LPARAM(&mut rects as *mut Vec<(i32, i32, u32, u32)> as isize);
    // SAFETY: `collect_monitor_rect` runs synchronously on this thread before
    // `EnumDisplayMonitors` returns and accesses `rects` exclusively via `data`.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(collect_monitor_rect), data) };
    rects
}

extern "system" fn collect_monitor_rect(
    monitor: HMONITOR,
    _hdc: HDC,
    _clip: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `monitor` is supplied by `EnumDisplayMonitors` and `info` is a
    // properly sized local `MONITORINFO` struct for `GetMonitorInfoW` to fill.
    if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        let r = info.rcMonitor;
        if r.right > r.left && r.bottom > r.top {
            // SAFETY: `data` points to the `Vec` lent exclusively by `monitor_rects`
            // for the synchronous duration of `EnumDisplayMonitors`.
            let rects = unsafe { &mut *(data.0 as *mut Vec<(i32, i32, u32, u32)>) };
            rects.push((
                r.left,
                r.top,
                (r.right - r.left) as u32,
                (r.bottom - r.top) as u32,
            ));
        }
    }
    TRUE
}

/// The text of a nul-ended UTF-16 field.
fn text(field: &[u16]) -> String {
    let end = field.iter().position(|&c| c == 0).unwrap_or(field.len());
    String::from_utf16_lossy(&field[..end])
}
