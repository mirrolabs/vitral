// SPDX-License-Identifier: AGPL-3.0-only
//! USB links on Windows: adapters whose description names networking over
//! USB with a device, as PowerShell lists them with their IPv4 addresses.
//!
//! Windows describes an Android phone sharing its connection as a "Remote
//! NDIS based Internet Sharing Device", a board set up as an NCM gadget as
//! a "UsbNcm Host Device", one set up for RNDIS as a "USB Ethernet/RNDIS
//! Gadget", and an iPhone as an "Apple Mobile Device Ethernet". A USB
//! Ethernet adapter is described as a network card ("Realtek USB GbE Family
//! Controller"), a wired network rather than a link to a device. No call is
//! made to Windows itself: PowerShell does the asking.

// Used on Windows only; its tests run everywhere.
#![cfg_attr(not(windows), allow(dead_code))]

use std::net::IpAddr;

use super::Address;

/// Words that, in an adapter's description, name networking over USB with
/// a device; compared ignoring case.
const LINK_WORDS: [&str; 3] = ["rndis", "ncm", "usbncm"];
/// Phrases that do; compared ignoring case.
const LINK_PHRASES: [&str; 2] = ["remote ndis", "apple mobile device ethernet"];

/// True if an adapter described as `description` is a USB link.
pub(super) fn is_usb_adapter(description: &str) -> bool {
    let description = description.to_ascii_lowercase();
    let word = description
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| LINK_WORDS.contains(&w));
    word || LINK_PHRASES.iter().any(|p| description.contains(p))
}

/// The PowerShell lines that list each active IPv4 address with the
/// description of its adapter, a tab between, one a line. Uses .NET's
/// `NetworkInterface` directly rather than WMI/CIM (`Get-NetIPAddress` /
/// `Get-NetAdapter`), which took 2–5 s per call. The loopback is filtered
/// out later by [`super::ordered`].
pub(super) const SCRIPT: &str =
    "[Net.NetworkInformation.NetworkInterface]::GetAllNetworkInterfaces() \
     | Where-Object { $_.OperationalStatus -eq 'Up' } \
     | ForEach-Object { $d = $_.Description; $_.GetIPProperties().UnicastAddresses \
     | Where-Object { $_.Address.AddressFamily -eq 'InterNetwork' } \
     | ForEach-Object { $d + [char]9 + $_.Address.IPAddressToString } }";

/// The descriptions and addresses [`SCRIPT`] lists.
pub(super) fn parse_adapters(text: &str) -> Vec<(String, IpAddr)> {
    text.lines()
        .filter_map(|line| {
            let (description, ip) = line.trim_end().rsplit_once('\t')?;
            Some((description.trim().to_owned(), ip.trim().parse().ok()?))
        })
        .collect()
}

fn powershell() -> std::path::PathBuf {
    if let Some(root) = std::env::var_os("SystemRoot") {
        let full = std::path::Path::new(&root)
            .join("System32")
            .join(r"WindowsPowerShell\v1.0\powershell.exe");
        if full.is_file() {
            return full;
        }
    }
    std::path::PathBuf::from("powershell.exe")
}

/// This computer's IPv4 addresses, and whether each is on a USB link.
pub(super) fn interfaces() -> Vec<Address> {
    let Ok(out) = std::process::Command::new(powershell())
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .output()
    else {
        return Vec::new();
    };
    parse_adapters(&String::from_utf8_lossy(&out.stdout))
        .into_iter()
        .map(|(description, ip)| Address {
            ip,
            usb: is_usb_adapter(&description),
        })
        .collect()
}
