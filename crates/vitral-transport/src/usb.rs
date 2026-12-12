// SPDX-License-Identifier: AGPL-3.0-only
//! Network links over a USB cable (docs/usb.md).
//!
//! A phone or tablet sharing its connection over USB (USB tethering), or a
//! board set up as a USB Ethernet gadget, shows on this computer as a
//! network interface of its own (RNDIS, NCM or ECM). Vitral's links run over
//! it as over any network; this module only tells which of this computer's
//! addresses are on such an interface, so that senders name them first and
//! say which devices are linked by cable.
//!
//! On Linux, an interface is a USB link when the kernel's driver of its
//! device is one of USB networking's (`linux`); on Windows, when its
//! adapter's description says so (`windows`). Elsewhere no address is a
//! USB link's.

use std::net::{IpAddr, UdpSocket};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

mod linux;
mod windows;

/// An address of this computer, and whether it is on a USB link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Address {
    pub ip: IpAddr,
    pub usb: bool,
}

/// How long the addresses read from the system are kept before a refresh:
/// a device plugged in is seen within this long.
const KEPT: Duration = Duration::from_secs(5);

/// Cached addresses, when they were read, and whether a background refresh
/// is already running.
struct Cache {
    when: Instant,
    found: Vec<Address>,
    refreshing: bool,
}

/// The addresses read last, and when.
static READ: Mutex<Option<Cache>> = Mutex::new(None);

/// Reads this computer's addresses from the system, in order.
fn read_addresses() -> Vec<Address> {
    ordered(interfaces(), route_address())
}

/// Updates `cache` with `found` read at `now` and clears the refresh flag.
fn store(cache: &Mutex<Option<Cache>>, found: Vec<Address>, now: Instant) {
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(Cache {
        when: now,
        found,
        refreshing: false,
    });
}

/// Returns cached addresses from `cache`, refreshing via `load`:
/// - when empty, runs `load` synchronously once;
/// - when fresh, returns the cached list at once;
/// - when stale and `require_fresh` is false, returns the cached list at
///   once and triggers `spawn_refresh` if none is running, so greeting a
///   peer never stalls on a slow OS query;
/// - when stale and `require_fresh` is true (e.g. an unknown local IP that
///   may be a newly plugged USB link), runs `load` synchronously.
fn cached_addresses(
    cache: &Mutex<Option<Cache>>,
    now: Instant,
    require_fresh: impl FnOnce(&[Address]) -> bool,
    load: impl FnOnce() -> Vec<Address>,
    spawn_refresh: impl FnOnce(),
) -> Vec<Address> {
    let mut trigger_bg = false;
    {
        let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = guard.as_mut() {
            let stale = now.saturating_duration_since(entry.when) >= KEPT;
            if !stale {
                return entry.found.clone();
            }
            if !require_fresh(&entry.found) {
                if !entry.refreshing {
                    entry.refreshing = true;
                    trigger_bg = true;
                }
                let found = entry.found.clone();
                drop(guard);
                if trigger_bg {
                    spawn_refresh();
                }
                return found;
            }
        }
    }
    let found = load();
    store(cache, found.clone(), now);
    found
}

/// Spawns one background thread to refresh [`READ`].
fn refresh_in_background() {
    let spawned = thread::Builder::new()
        .name("usb-addresses".into())
        .spawn(|| {
            let found = read_addresses();
            store(&READ, found, Instant::now());
        });
    if spawned.is_err() {
        let mut guard = READ.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = guard.as_mut() {
            entry.refreshing = false;
        }
    }
}

/// This computer's addresses that devices may reach it at (IPv4, not the
/// loopback): those of USB links first, then the one it sends from by
/// default, then the others. Empty if the system says none.
pub fn addresses() -> Vec<Address> {
    cached_addresses(
        &READ,
        Instant::now(),
        |_| false,
        read_addresses,
        refresh_in_background,
    )
}

/// True if `ip`, an address of this computer, is on a USB link: a link
/// that arrived at it came over a cable. Known cached addresses answer at
/// once and refresh in the background so greeting a peer never stalls; an
/// address not yet seen refreshes synchronously so a newly plugged cable
/// is recognised immediately.
pub fn is_usb(ip: IpAddr) -> bool {
    let ip = unmapped(ip);
    let found = cached_addresses(
        &READ,
        Instant::now(),
        |cached| !cached.iter().any(|a| a.ip == ip),
        read_addresses,
        refresh_in_background,
    );
    found.iter().any(|a| a.usb && a.ip == ip)
}

/// `ip` without the IPv6 form an IPv4 address takes on a socket that
/// listens on both.
fn unmapped(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        v4 => v4,
    }
}

/// `found` in the order devices should try them: USB links first, then
/// `route` (the address this computer sends from by default), then the
/// others, each once; the loopback left out, and link-local addresses
/// except on a USB link, where a board without a DHCP server leaves both
/// sides with one.
pub(crate) fn ordered(found: Vec<Address>, route: Option<IpAddr>) -> Vec<Address> {
    let mut kept: Vec<Address> = Vec::new();
    for address in found {
        let link_local = matches!(address.ip, IpAddr::V4(v4) if v4.is_link_local());
        if address.ip.is_loopback() || address.ip.is_unspecified() || (link_local && !address.usb) {
            continue;
        }
        match kept.iter_mut().find(|k| k.ip == address.ip) {
            Some(k) => k.usb |= address.usb,
            None => kept.push(address),
        }
    }
    if let Some(route) = route.filter(|r| !r.is_loopback() && !r.is_unspecified()) {
        if !kept.iter().any(|k| k.ip == route) {
            kept.push(Address {
                ip: route,
                usb: false,
            });
        }
    }
    // Stable: the system's order stays within each group.
    kept.sort_by_key(|a| match (a.usb, Some(a.ip) == route) {
        (true, _) => 0,
        (false, true) => 1,
        (false, false) => 2,
    });
    kept
}

/// The address this computer would send from to the internet: its address
/// on the network it is on. Nothing is sent to find it.
fn route_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    // A documentation address: the system picks the route, no packet leaves.
    socket.connect("192.0.2.1:9").ok()?;
    Some(socket.local_addr().ok()?.ip())
}

/// This computer's addresses and whether each is on a USB link, as the
/// system says them.
fn interfaces() -> Vec<Address> {
    #[cfg(target_os = "linux")]
    return linux::interfaces();
    #[cfg(windows)]
    return windows::interfaces();
    #[cfg(not(any(target_os = "linux", windows)))]
    Vec::new()
}

#[cfg(test)]
mod tests;
