// SPDX-License-Identifier: AGPL-3.0-only
//! How a sender tells the user where devices open the receiver page: its
//! addresses, those of USB links first (docs/usb.md), and the QR code.

use std::io;
use std::path::Path;

use super::server::Server;

/// The hosts browsers reach the server at `addr` on, each with whether it
/// is on a USB link, and the port: this computer's addresses when it
/// listens on every address, which takes in USB links plugged in later,
/// those of USB links first ([`crate::usb`]).
pub(super) fn reachable(addr: &str) -> (Vec<(String, bool)>, String) {
    let (host, port) = addr.rsplit_once(':').unwrap_or((addr, "80"));
    let hosts = match host {
        "0.0.0.0" | "[::]" | "" => local_hosts(),
        h => vec![(h.to_owned(), false)],
    };
    let hosts = if hosts.is_empty() {
        vec![("<this computer's address>".to_owned(), false)]
    } else {
        hosts
    };
    (hosts, port.to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
fn local_hosts() -> Vec<(String, bool)> {
    crate::usb::addresses()
        .into_iter()
        .map(|a| (a.ip.to_string(), a.usb))
        .collect()
}

#[cfg(target_arch = "wasm32")]
fn local_hosts() -> Vec<(String, bool)> {
    Vec::new()
}

/// The address on the network devices open the page at, and those of USB
/// links, out of what [`reachable`] found.
fn split(hosts: &[(String, bool)]) -> (String, Vec<&str>) {
    let usb = hosts.iter().filter(|h| h.1).map(|h| h.0.as_str()).collect();
    let network = hosts
        .iter()
        .find(|h| !h.1)
        .or(hosts.first())
        .map_or_else(String::new, |h| h.0.clone());
    (network, usb)
}

/// Tells the user how to open the receiver page: the sender's own page,
/// and, with a published page, a QR code that opens it connected to this
/// sender over WebTransport, through a USB link first where there is one.
pub(super) fn announce(
    program: &str,
    server: &Server,
    addr: &str,
    page: &str,
    dir: &Path,
) -> io::Result<()> {
    let (hosts, port) = reachable(addr);
    let (host, usb) = split(&hosts);
    let local = format!("http://{host}:{port}");
    #[cfg(all(feature = "webtransport", not(target_arch = "wasm32")))]
    if page != super::LOCAL_PAGE {
        use super::{certs, page};
        use crate::log_lines;
        let mut origins = page::page_origins(page).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "--web-page: not an address")
        })?;
        let bind: std::net::SocketAddr = addr
            .parse()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "--web: not an address"))?;
        let schedule = certs::Schedule::load_or_create(dir, certs::now())?;
        let fingerprints = schedule.fingerprints(certs::now(), 2);
        // The sender's own page, on this computer, may use WebTransport too.
        origins.extend([
            format!("http://127.0.0.1:{port}"),
            format!("http://localhost:{port}"),
        ]);
        server.add_webtransport(bind, schedule, origins)?;
        let at = |ip| std::net::SocketAddr::new(ip, bind.port());
        let over_usb: Vec<std::net::SocketAddr> =
            usb.iter().filter_map(|h| h.parse().ok()).map(at).collect();
        let url = page::page_url(
            page,
            at(host.parse().unwrap_or(bind.ip())),
            &over_usb,
            &fingerprints,
        );
        if !usb.is_empty() {
            eprintln!(
                "{program}: linked by USB at {}: a device on the cable connects through it",
                usb.join(", ")
            );
        }
        eprintln!("{program}: {}", log_lines::page(&url));
        if let Some(code) = page::qr_code(&url) {
            eprintln!("{code}");
        }
        eprintln!("{program}: {}", log_lines::local_page(&local));
        return Ok(());
    }
    let _ = (server, page, dir);
    // A device on a USB cable opens the page there; the code shows it, as a
    // USB link is there only while a device is on the cable.
    let shown = match usb.first() {
        Some(cable) => {
            let cable = format!("http://{cable}:{port}");
            eprintln!(
                "{program}: open {cable} in a browser on the device linked by USB, \
                 or {local} on the network"
            );
            cable
        }
        None => {
            eprintln!("{program}: open {local} in a browser on the receiving device");
            local
        }
    };
    #[cfg(all(feature = "webtransport", not(target_arch = "wasm32")))]
    if !shown.contains('<') {
        if let Some(code) = super::page::qr_code(&shown) {
            eprintln!("{code}");
        }
    }
    #[cfg(not(all(feature = "webtransport", not(target_arch = "wasm32"))))]
    let _ = shown;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_given_is_the_one_named() {
        let (hosts, port) = reachable("192.168.1.5:7421");
        assert_eq!(hosts, vec![("192.168.1.5".to_owned(), false)]);
        assert_eq!(port, "7421");
        let (hosts, port) = reachable("0.0.0.0:7421");
        assert_eq!(port, "7421");
        assert!(!hosts.is_empty());
        assert!(hosts.iter().all(|(h, _)| h != "127.0.0.1"));
    }

    #[test]
    fn the_network_is_named_apart_from_usb_links() {
        let hosts = vec![
            ("10.55.0.2".to_owned(), true),
            ("192.168.42.37".to_owned(), true),
            ("192.168.1.23".to_owned(), false),
        ];
        let (network, usb) = split(&hosts);
        assert_eq!(network, "192.168.1.23");
        assert_eq!(usb, ["10.55.0.2", "192.168.42.37"]);
        // Linked by USB only: the cable is the network too.
        let (network, usb) = split(&hosts[..1]);
        assert_eq!((network.as_str(), usb), ("10.55.0.2", vec!["10.55.0.2"]));
    }
}
