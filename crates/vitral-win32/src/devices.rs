// SPDX-License-Identifier: AGPL-3.0-only
//! Installs a driver for a device that no hardware announces, as the
//! system's own tool for it does (devcon): a virtual display adapter. A
//! device node of the display class is made with the driver's hardware ID,
//! unless one already exists, and the driver is installed on it from its
//! INF file; the system checks the driver's signature as for any other.
//! It needs an administrator.

use std::path::Path;

use windows::core::{BOOL, HSTRING};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiCallClassInstaller, SetupDiCreateDeviceInfoList, SetupDiCreateDeviceInfoW,
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDeviceRegistryPropertyW, SetupDiSetDeviceRegistryPropertyW,
    UpdateDriverForPlugAndPlayDevicesW, DICD_GENERATE_ID, DIF_REGISTERDEVICE,
    GUID_DEVCLASS_DISPLAY, HDEVINFO, INSTALLFLAG_FORCE, SETUP_DI_GET_CLASS_DEVS_FLAGS,
    SPDRP_HARDWAREID, SP_DEVINFO_DATA,
};

type Result<T> = std::result::Result<T, String>;

/// A device information set, destroyed when dropped.
struct Set(HDEVINFO);

impl Drop for Set {
    fn drop(&mut self) {
        // SAFETY: the set came from the system and is destroyed once.
        let _ = unsafe { SetupDiDestroyDeviceInfoList(self.0) };
    }
}

/// `text` as a list of one string, in UTF-16, ended by two zeros.
fn multi_string(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0, 0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// True if a display device with `hardware_id` exists, present or not.
pub fn exists(hardware_id: &str) -> bool {
    // SAFETY: asks for the display class's devices; the GUID is a static.
    let found = unsafe {
        SetupDiGetClassDevsW(
            Some(&GUID_DEVCLASS_DISPLAY),
            None,
            None,
            SETUP_DI_GET_CLASS_DEVS_FLAGS(0),
        )
    };
    let Ok(set) = found.map(Set) else {
        return false;
    };
    let wanted = hardware_id.to_lowercase();
    for index in 0.. {
        let mut device = SP_DEVINFO_DATA {
            cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        // SAFETY: the set is valid and `device` is a sized local to fill.
        if unsafe { SetupDiEnumDeviceInfo(set.0, index, &mut device) }.is_err() {
            break;
        }
        let mut ids = [0u8; 1024];
        // SAFETY: the buffer is a local of the length passed; the call
        // writes at most that much.
        let read = unsafe {
            SetupDiGetDeviceRegistryPropertyW(
                set.0,
                &device,
                SPDRP_HARDWAREID,
                None,
                Some(&mut ids),
                None,
            )
        };
        if read.is_err() {
            continue;
        }
        let units: Vec<u16> = ids
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        let named = String::from_utf16_lossy(&units)
            .split('\0')
            .any(|id| id.to_lowercase() == wanted);
        if named {
            return true;
        }
    }
    false
}

/// Makes a display device node with `hardware_id`.
fn create(hardware_id: &str) -> Result<()> {
    // SAFETY: makes an empty set for the display class; the GUID is a
    // static.
    let set = unsafe { SetupDiCreateDeviceInfoList(Some(&GUID_DEVCLASS_DISPLAY), None) }
        .map(Set)
        .map_err(|e| format!("a device list: {e}"))?;
    let mut device = SP_DEVINFO_DATA {
        cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
        ..Default::default()
    };
    // SAFETY: the set is valid, the strings live through the call, and
    // `device` is a sized local to fill.
    unsafe {
        SetupDiCreateDeviceInfoW(
            set.0,
            &HSTRING::from("Display"),
            &GUID_DEVCLASS_DISPLAY,
            &HSTRING::new(),
            None,
            DICD_GENERATE_ID,
            Some(&mut device),
        )
    }
    .map_err(|e| format!("a device: {e}"))?;
    let ids = multi_string(hardware_id);
    // SAFETY: the set and device are valid; the buffer is a local slice.
    unsafe { SetupDiSetDeviceRegistryPropertyW(set.0, &mut device, SPDRP_HARDWAREID, Some(&ids)) }
        .map_err(|e| format!("the hardware ID: {e}"))?;
    // SAFETY: the set and device are valid and complete.
    unsafe { SetupDiCallClassInstaller(DIF_REGISTERDEVICE, set.0, Some(&device)) }
        .map_err(|e| format!("registering the device: {e}"))
}

/// Installs the driver of `inf` on the device with `hardware_id`, making
/// the device first if there is none. Returns true if the system asks to
/// restart.
pub fn install(hardware_id: &str, inf: &Path) -> Result<bool> {
    if !exists(hardware_id) {
        create(hardware_id)?;
    }
    let mut restart = BOOL(0);
    // SAFETY: both strings live through the call, and `restart` is a local
    // the call fills.
    unsafe {
        UpdateDriverForPlugAndPlayDevicesW(
            None,
            &HSTRING::from(hardware_id),
            &HSTRING::from(inf.as_os_str()),
            INSTALLFLAG_FORCE,
            Some(&mut restart),
        )
    }
    .map_err(|e| format!("installing the driver: {e}"))?;
    Ok(restart.as_bool())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hardware_id_is_a_list_of_one() {
        let bytes = multi_string("Root\\X");
        assert_eq!(bytes.len(), (6 + 2) * 2);
        assert_eq!(&bytes[bytes.len() - 4..], &[0, 0, 0, 0]);
    }
}
