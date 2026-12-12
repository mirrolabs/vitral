// SPDX-License-Identifier: AGPL-3.0-only
//! Detects phones plugged in over USB even when `adb` is missing, USB
//! debugging is off, or OEM USB drivers are not installed yet — and offers a
//! one-click `winget` installer for Google Platform Tools (`adb`) on Windows.

use std::path::PathBuf;
use std::process::Command;

use crate::activation::hide_window;

/// A phone or tablet seen on USB without an active ADB or tethering link yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbPhone {
    pub name: String,
    /// True for Android devices (support ADB debugging or USB tethering);
    /// false for Apple iOS/iPadOS devices (USB tethering only).
    pub android: bool,
}

/// Known USB vendor IDs (lowercase 4-hex) for Android phone/tablet makers.
const ANDROID_VIDS: &[&str] = &[
    "04e8", // Samsung
    "18d1", // Google / Pixel
    "2717", // Xiaomi / Redmi / POCO
    "22b8", // Motorola
    "2a70", // OnePlus
    "12d1", // Huawei / Honor
    "22d9", // OPPO / Realme / OnePlus
    "2d95", // Vivo
    "0fce", // Sony
    "0b05", // ASUS
    "1004", // LG
    "0489", // Nokia / Foxconn
    "2e04", // Nothing
    "19d2", // ZTE
    "0bb4", // HTC
    "17ef", // Lenovo
    "0e8d", // MediaTek Android
];

const APPLE_VID: &str = "05ac";

/// Detects a plugged-in USB phone on the current operating system.
pub fn detect_usb_phone() -> Option<UsbPhone> {
    #[cfg(windows)]
    {
        detect_windows_usb_phone()
    }
    #[cfg(target_os = "linux")]
    {
        detect_linux_usb_phone()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        None
    }
}

/// True when one-click `adb` installation via `winget` is available on this PC.
pub fn can_install_adb() -> bool {
    #[cfg(windows)]
    {
        find_winget().is_some()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Installs Google Platform Tools (`adb`) via `winget` on Windows.
pub fn install_adb() -> Result<(), String> {
    #[cfg(windows)]
    {
        let winget = find_winget().ok_or_else(|| "winget not available".to_owned())?;
        let mut cmd = Command::new(winget);
        cmd.args([
            "install",
            "--id",
            "Google.PlatformTools",
            "--exact",
            "--accept-source-agreements",
            "--accept-package-agreements",
            "--silent",
        ]);
        hide_window(&mut cmd);
        let out = cmd.output().map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            let msg = if err.is_empty() {
                String::from_utf8_lossy(&out.stdout).trim().to_owned()
            } else {
                err
            };
            Err(msg)
        }
    }
    #[cfg(not(windows))]
    {
        let _ = hide_window as fn(&mut Command);
        let _ = PathBuf::new();
        Err("automatic adb install is only supported on Windows".to_owned())
    }
}

#[cfg(windows)]
fn find_winget() -> Option<PathBuf> {
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        let app = local.join(r"Microsoft\WindowsApps\winget.exe");
        if app.is_file() {
            return Some(app);
        }
    }
    let mut probe = Command::new("winget");
    probe.arg("--version");
    hide_window(&mut probe);
    probe
        .output()
        .is_ok_and(|o| o.status.success())
        .then(|| PathBuf::from("winget"))
}

#[cfg(windows)]
fn detect_windows_usb_phone() -> Option<UsbPhone> {
    const SCRIPT: &str =
        "Get-PnpDevice -PresentOnly -Class WPD,AndroidUsbDeviceClass,USBDevice -ErrorAction SilentlyContinue \
         | ForEach-Object { $_.Class + [char]9 + $_.InstanceId + [char]9 + $_.FriendlyName }";
    let mut cmd = Command::new(crate::activation::system_powershell());
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT]);
    hide_window(&mut cmd);
    let out = cmd.output().ok()?;
    parse_windows_usb_phones(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(target_os = "linux")]
fn detect_linux_usb_phone() -> Option<UsbPhone> {
    let entries = std::fs::read_dir("/sys/bus/usb/devices").ok()?;
    for entry in entries.flatten() {
        let dir = entry.path();
        let Ok(vid) = std::fs::read_to_string(dir.join("idVendor")) else {
            continue;
        };
        let vid = vid.trim().to_ascii_lowercase();
        let product = std::fs::read_to_string(dir.join("product"))
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let manufacturer = std::fs::read_to_string(dir.join("manufacturer"))
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let name = product
            .or(manufacturer)
            .unwrap_or_else(|| "USB device".to_owned());
        if let Some(phone) = classify_usb_vendor(&vid, &name) {
            return Some(phone);
        }
    }
    None
}

/// Extracts `VID_xxxx` (lowercase 4-hex) from a Windows PnP instance ID.
#[cfg_attr(not(windows), allow(dead_code))]
fn extract_vid(instance_id: &str) -> Option<String> {
    let upper = instance_id.to_ascii_uppercase();
    let idx = upper.find("VID_")?;
    let hex = upper.get(idx + 4..idx + 8)?;
    hex.bytes()
        .all(|b| b.is_ascii_hexdigit())
        .then(|| hex.to_ascii_lowercase())
}

/// Classifies a USB vendor ID + device name into an Android or Apple mobile device.
pub fn classify_usb_vendor(vid: &str, name: &str) -> Option<UsbPhone> {
    let vid = vid.to_ascii_lowercase();
    let lower = name.to_ascii_lowercase();
    if vid == APPLE_VID {
        // Ignore Apple keyboards/mice/audio dongles; keep iPhone/iPad/Mobile.
        if lower.contains("iphone") || lower.contains("ipad") || lower.contains("mobile") {
            return Some(UsbPhone {
                name: name.to_owned(),
                android: false,
            });
        }
        return None;
    }
    if ANDROID_VIDS.contains(&vid.as_str()) {
        return Some(UsbPhone {
            name: name.to_owned(),
            android: true,
        });
    }
    None
}

/// Parses tab-separated `Class\tInstanceId\tFriendlyName` lines from Windows PnP,
/// preferring friendly WPD device names over generic `ADB Interface` entries.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_windows_usb_phones(output: &str) -> Option<UsbPhone> {
    let mut fallback = None;
    for line in output.lines() {
        let mut cols = line.splitn(3, '\t');
        let (Some(class), Some(id), Some(name)) = (cols.next(), cols.next(), cols.next()) else {
            continue;
        };
        let name = name.trim();
        let id = id.trim();
        if name.is_empty() || id.to_ascii_uppercase().starts_with(r"SWD\WPDBUSENUM\") {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if lower.contains("microphone") || lower.contains("webcam") || lower.contains("camera") {
            continue;
        }
        let vid = extract_vid(id);
        let classified = vid
            .as_deref()
            .and_then(|v| classify_usb_vendor(v, name))
            .or_else(|| {
                if class.eq_ignore_ascii_case("AndroidUsbDeviceClass")
                    || (class.eq_ignore_ascii_case("WPD")
                        && id.to_ascii_uppercase().starts_with(r"USB\VID_"))
                {
                    let apple = lower.contains("iphone") || lower.contains("ipad");
                    Some(UsbPhone {
                        name: name.to_owned(),
                        android: !apple,
                    })
                } else {
                    None
                }
            });
        let Some(phone) = classified else {
            continue;
        };
        if class.eq_ignore_ascii_case("WPD") {
            return Some(phone);
        }
        if fallback.is_none() {
            fallback = Some(phone);
        }
    }
    fallback
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windows_wpd_and_adb_phones_while_ignoring_flash_drives_and_audio() {
        let out = "\
WPD\tSWD\\WPDBUSENUM\\_??_USBSTOR#DISK\tKINGSTON USB\r\n\
USBDevice\tUSB\\VID_1B3F&PID_2019\\5&1\tUSB Microphone\r\n\
USBDevice\tUSB\\VID_04E8&PID_6860&MI_01\\7&1\tADB Interface\r\n\
WPD\tUSB\\VID_04E8&PID_6860&MI_00\\7&1\tGalaxy phone\r\n";
        let found = parse_windows_usb_phones(out).unwrap();
        assert_eq!(found.name, "Galaxy phone");
        assert!(found.android);
    }

    #[test]
    fn distinguishes_apple_iphone_from_android_and_ignores_non_mobile() {
        let iphone = "WPD\tUSB\\VID_05AC&PID_12A8\\00008110\tApple iPhone\n";
        let found = parse_windows_usb_phones(iphone).unwrap();
        assert_eq!(found.name, "Apple iPhone");
        assert!(!found.android);

        let pixel = classify_usb_vendor("18d1", "Pixel 9").unwrap();
        assert!(pixel.android);
        assert!(classify_usb_vendor("05ac", "Magic Keyboard").is_none());
        assert!(classify_usb_vendor("046d", "Logitech Mouse").is_none());
    }
}
