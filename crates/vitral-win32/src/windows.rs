// SPDX-License-Identifier: AGPL-3.0-only
//! The windows a user switches between, for a device to bring one to its
//! screen or send it to another monitor (`docs/bring-windows.md`): listed
//! here with their titles, programs and monitors, and moved by [`moves`].
//!
//! Every handle these calls take is one this program's own enumeration
//! gave: the windows `EnumWindows` lists, the monitors
//! `EnumDisplayMonitors` lists. A device names a window by a number the
//! sender gave it and a monitor by its place in the sender's list; the
//! sender looks both up in its own tables, and [`moves::bring`] moves a
//! window only if it is still among those listed now. No value a peer sent
//! reaches a call.

pub mod moves;

use std::sync::OnceLock;

use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, HANDLE, HWND, LPARAM, RECT, TRUE,
};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO,
    MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel,
    TokenUIAccess, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken,
    QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindow, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, GWL_EXSTYLE, GW_OWNER,
};

use crate::window_place::{is_vitral, program_name, switchable, Edges, Seen};

/// The most windows listed.
const MOST: usize = 64;
/// The longest title read, in UTF-16 units; the list cuts it shorter.
const TITLE: usize = 256;

/// A window a user switches between.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Switchable {
    /// Its handle, as a number: it stays while the window lives.
    pub handle: u64,
    pub title: String,
    /// Its program's file name without `.exe`, or empty.
    pub program: String,
    /// The device name of its monitor (`\\.\DISPLAY2`), the nearest if it
    /// is on none.
    pub monitor: String,
    pub minimized: bool,
    /// Runs at a higher privilege level than this process (Windows UIPI) and
    /// cannot be moved remotely.
    pub elevated: bool,
}

/// A monitor, by its device name, with its bounds and its work area (less
/// the taskbar), left, top, right and bottom in physical pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorArea {
    pub device: String,
    pub bounds: Edges,
    pub work: Edges,
    /// It is the main display.
    pub primary: bool,
}

/// The windows Alt+Tab switches between, in the order the system lists
/// them, the topmost first, at most 64; not those of Vitral's programs.
pub fn list() -> Vec<Switchable> {
    let mut handles: Vec<HWND> = Vec::new();
    let lent = LPARAM(&mut handles as *mut Vec<HWND> as isize);
    // SAFETY: `found` is called on this thread before EnumWindows returns,
    // with `lent`, the address of `handles`, which outlives the call and is
    // used by nothing else meanwhile.
    if unsafe { EnumWindows(Some(found), lent) }.is_err() {
        return Vec::new();
    }
    // SAFETY: the call takes nothing and touches no memory of this program.
    let own = unsafe { GetCurrentProcessId() };
    handles
        .into_iter()
        .filter_map(|window| describe(window, own))
        .take(MOST)
        .collect()
}

/// Notes one window handle in the list `lent` points to, and goes on.
extern "system" fn found(window: HWND, lent: LPARAM) -> BOOL {
    // SAFETY: `lent` is the address of the Vec that `list` lent to
    // EnumWindows, alive and borrowed by nothing else during the call.
    let handles = unsafe { &mut *(lent.0 as *mut Vec<HWND>) };
    handles.push(window);
    TRUE
}

/// What the system says of `window`, if it is one a user switches between
/// and not of this program (`own`) or another of Vitral's.
fn describe(window: HWND, own: u32) -> Option<Switchable> {
    // SAFETY: the handle is a value the system checks; a window closed
    // since it was listed gives false.
    if !unsafe { IsWindowVisible(window) }.as_bool() {
        return None;
    }
    // SAFETY: the handle is a value the system checks; a window gone gives
    // 0, no style.
    let ex_style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32;
    // SAFETY: the handle is a value the system checks; no owner is an error.
    let owned = unsafe { GetWindow(window, GW_OWNER) }.is_ok();
    let mut cloaked = 0u32;
    // SAFETY: `cloaked` is a u32 of this frame, of the size given, which is
    // what this attribute writes; the handle is a value the system checks.
    let cloaked_read = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        )
    };
    // SAFETY: the handle is a value the system checks.
    let length = unsafe { GetWindowTextLengthW(window) }.max(0) as usize;
    let seen = Seen {
        ex_style,
        owned,
        cloaked: cloaked_read.is_ok() && cloaked != 0,
        title: length,
    };
    if !switchable(seen) {
        return None;
    }
    let mut pid = 0u32;
    // SAFETY: `pid` is a u32 of this frame, which the call writes; the
    // handle is a value the system checks.
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    let (program, elevated) = process_info(pid);
    if pid == own || is_vitral(&program) {
        return None;
    }
    let mut title = vec![0u16; TITLE];
    // SAFETY: `title` is this frame's buffer, whose length the call is
    // given and does not write past; the handle is a value the system checks.
    let read = unsafe { GetWindowTextW(window, &mut title) }.max(0) as usize;
    // SAFETY: the handle is a value the system checks; with this flag the
    // call always gives a monitor.
    let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
    // SAFETY: the handle is a value the system checks.
    let minimized = unsafe { IsIconic(window) }.as_bool();
    Some(Switchable {
        handle: window.0 as usize as u64,
        title: String::from_utf16_lossy(&title[..read.min(TITLE)]),
        program,
        monitor: monitor_info(monitor).map(|m| m.device).unwrap_or_default(),
        minimized,
        elevated,
    })
}

/// The file name of process `pid`'s program, without `.exe`, and whether it
/// runs at a higher privilege level than this process (blocked by UIPI).
fn process_info(pid: u32) -> (String, bool) {
    // SAFETY: the call takes values and gives a handle this function owns,
    // closed below.
    let process = match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(handle) => handle,
        Err(err) => {
            let denied = err.code() == ERROR_ACCESS_DENIED.to_hresult();
            return (String::new(), denied);
        }
    };
    let mut path = vec![0u16; 1024];
    let mut size = path.len() as u32;
    // SAFETY: `path` is this function's buffer of `size` units, which the
    // call writes no further than and then sets `size` to what it wrote;
    // `process` is the handle opened above.
    let named = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut size,
        )
    };
    let elevated = is_higher_privilege(process);
    // SAFETY: `process` is the handle opened above, closed once.
    let _ = unsafe { CloseHandle(process) };
    let program = match named {
        Ok(()) => program_name(&String::from_utf16_lossy(
            &path[..(size as usize).min(path.len())],
        )),
        Err(_) => String::new(),
    };
    (program, elevated)
}

/// True if `process` has a higher integrity level or UIAccess flag than this
/// process, so Windows UIPI refuses `SetWindowPos` on its windows.
fn is_higher_privilege(process: HANDLE) -> bool {
    static OWN: OnceLock<(u32, u32)> = OnceLock::new();
    let (own_rid, own_ui) = *OWN.get_or_init(|| {
        // SAFETY: `GetCurrentProcess` returns a pseudo-handle needing no close.
        let current = unsafe { GetCurrentProcess() };
        token_level(current).unwrap_or((0x2000, 0))
    });
    match token_level(process) {
        Some((rid, ui)) => rid > own_rid || (rid == own_rid && ui > own_ui),
        // Access denied reading a live process's token means higher privilege.
        None => true,
    }
}

/// Reads `(integrity_rid, ui_access)` from `process`'s token, if permitted.
fn token_level(process: HANDLE) -> Option<(u32, u32)> {
    let mut token = HANDLE::default();
    // SAFETY: `process` is a valid handle and `token` is a local out-handle
    // closed before this function returns.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.ok()?;
    let rid = integrity_rid(token);
    let ui = ui_access(token);
    // SAFETY: `token` was opened above and is closed once.
    let _ = unsafe { CloseHandle(token) };
    Some((rid?, ui.unwrap_or(0)))
}

/// Reads the mandatory integrity RID (e.g. `0x2000` medium, `0x3000` high).
fn integrity_rid(token: HANDLE) -> Option<u32> {
    let mut need = 0u32;
    // SAFETY: querying required buffer length with null buffer and zero size.
    let _ = unsafe { GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut need) };
    let size = usize::try_from(need).ok()?;
    if size < size_of::<TOKEN_MANDATORY_LABEL>() {
        return None;
    }
    let mut buf = vec![0u8; size];
    // SAFETY: `buf` is at least `need` bytes and stays alive while reading the label.
    unsafe {
        GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(buf.as_mut_ptr().cast()),
            need,
            &mut need,
        )
    }
    .ok()?;
    // SAFETY: `GetTokenInformation` wrote a `TOKEN_MANDATORY_LABEL` at the start of `buf`.
    let label = unsafe { std::ptr::read_unaligned(buf.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()) };
    let sid = label.Label.Sid;
    if sid.is_invalid() {
        return None;
    }
    // SAFETY: `sid` points into `buf`, which stays live through these reads.
    let count_ptr = unsafe { GetSidSubAuthorityCount(sid) };
    if count_ptr.is_null() {
        return None;
    }
    // SAFETY: `count_ptr` is a valid non-null pointer into the SID inside `buf`.
    let count = unsafe { *count_ptr };
    if count == 0 {
        return None;
    }
    // SAFETY: `count - 1` is the last valid sub-authority index of `sid`.
    let rid_ptr = unsafe { GetSidSubAuthority(sid, u32::from(count - 1)) };
    if rid_ptr.is_null() {
        return None;
    }
    // SAFETY: `rid_ptr` is a valid non-null pointer into the SID inside `buf`.
    Some(unsafe { *rid_ptr })
}

/// Reads the `TokenUIAccess` flag (non-zero for UIAccess-elevated windows).
fn ui_access(token: HANDLE) -> Option<u32> {
    let mut value = 0u32;
    let mut need = 0u32;
    // SAFETY: `value` is a `u32` matching `TokenUIAccess` output size.
    unsafe {
        GetTokenInformation(
            token,
            TokenUIAccess,
            Some((&mut value as *mut u32).cast()),
            size_of::<u32>() as u32,
            &mut need,
        )
    }
    .ok()?;
    Some(value)
}

/// The monitors of the desktop, with their work areas.
pub fn monitors() -> Vec<MonitorArea> {
    let mut found: Vec<MonitorArea> = Vec::new();
    let lent = LPARAM(&mut found as *mut Vec<MonitorArea> as isize);
    // SAFETY: `monitor_found` runs on this thread before EnumDisplayMonitors
    // returns, and uses `found` only through `lent`, its address.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(monitor_found), lent) };
    found
}

extern "system" fn monitor_found(monitor: HMONITOR, _: HDC, _: *mut RECT, lent: LPARAM) -> BOOL {
    if let Some(area) = monitor_info(monitor) {
        // SAFETY: `lent` is the address of the Vec that `monitors` lent for
        // the time of EnumDisplayMonitors, used by nothing else meanwhile.
        let found = unsafe { &mut *(lent.0 as *mut Vec<MonitorArea>) };
        found.push(area);
    }
    TRUE
}

/// What the system says of a monitor it gave.
fn monitor_info(monitor: HMONITOR) -> Option<MonitorArea> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: `info` is a MONITORINFOEXW of this frame whose size says so,
    // which the call fills, its first field being the MONITORINFO it takes;
    // the handle is one the system gave.
    let read = unsafe {
        GetMonitorInfoW(
            monitor,
            (&mut info as *mut MONITORINFOEXW).cast::<MONITORINFO>(),
        )
    };
    if !read.as_bool() {
        return None;
    }
    let edges = |r: RECT| (r.left, r.top, r.right, r.bottom);
    let end = info
        .szDevice
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(info.szDevice.len());
    Some(MonitorArea {
        device: String::from_utf16_lossy(&info.szDevice[..end]),
        bounds: edges(info.monitorInfo.rcMonitor),
        work: edges(info.monitorInfo.rcWork),
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
    })
}
