// SPDX-License-Identifier: AGPL-3.0-only
//! USB links on Linux: which network interfaces are, as `/sys/class/net`
//! tells, and this computer's addresses on each, as `ip` lists them.
//!
//! An interface is a USB link when the driver of its device is one of the
//! kernel's for networking over USB with a device (RNDIS from Android's
//! tethering, NCM and ECM from a board set up as a gadget, an iPhone's),
//! which only bind devices on a USB bus; or, on the board, when it is the
//! gadget's own interface. A USB Ethernet adapter, whose driver is a
//! network card's (such as `r8152`), is a wired network, not a link to a
//! device. A virtual interface named as those drivers name theirs (`usb0`)
//! is taken for one too, so that a test can stand in for a cable with a
//! pair of virtual interfaces.

// Used on Linux only; its tests run everywhere.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::net::IpAddr;
use std::path::Path;

use super::Address;

/// The kernel's drivers for networking over USB with a device.
const LINK_DRIVERS: [&str; 6] = [
    "rndis_host",
    "cdc_ncm",
    "cdc_ether",
    "cdc_eem",
    "cdc_subset",
    "ipheth",
];

/// True if interface `name` of `net` (`/sys/class/net`) is a USB link.
pub(super) fn is_usb_link(net: &Path, name: &str) -> bool {
    let device = net.join(name).join("device");
    let Ok(resolved) = std::fs::canonicalize(&device) else {
        // No device: a virtual interface, a link only by its name.
        return name.starts_with("usb");
    };
    // The board's own end of the cable: an interface of the USB gadget.
    let gadget = resolved
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with("gadget"));
    let driver = std::fs::read_link(device.join("driver")).ok();
    let driver = driver
        .as_deref()
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    gadget || LINK_DRIVERS.contains(&driver)
}

/// The interfaces and IPv4 addresses `ip -o -4 addr show` lists, one a
/// line: `4: usb0    inet 10.55.0.2/24 brd ... scope global usb0\ ...`.
pub(super) fn parse_ip_addr(text: &str) -> Vec<(String, IpAddr)> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            words.next()?.strip_suffix(':')?;
            // A pair of virtual interfaces names its peer: `veth0@veth1`.
            let name = words.next()?.split('@').next()?.to_owned();
            if words.next()? != "inet" {
                return None;
            }
            let ip = words.next()?.split('/').next()?.parse().ok()?;
            Some((name, ip))
        })
        .collect()
}

/// This computer's IPv4 addresses, and whether each is on a USB link.
pub(super) fn interfaces() -> Vec<Address> {
    let Ok(out) = std::process::Command::new("ip")
        .args(["-o", "-4", "addr", "show"])
        .output()
    else {
        return Vec::new();
    };
    let net = Path::new("/sys/class/net");
    parse_ip_addr(&String::from_utf8_lossy(&out.stdout))
        .into_iter()
        .map(|(name, ip)| Address {
            ip,
            usb: is_usb_link(net, &name),
        })
        .collect()
}
