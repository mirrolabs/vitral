// SPDX-License-Identifier: AGPL-3.0-only
//! The routes from a page to its computer over WebTransport: the addresses
//! the fragment of its address names (spec section 3.3), those of USB links
//! (`u`) first, then the one on the network (`a`), each once
//! (docs/usb.md). A link that fails before the computer answers gives way
//! to the next; a link through the network gives way to a USB link once
//! one answers.

use crate::convert::sender_from_fragment;

/// Most addresses of USB links a fragment may name.
const MOST_USB: usize = 4;

/// How long the page waits before linking again after a link that worked
/// closed: almost not at all.
const RECONNECT_SOON_MS: f64 = 300.0;
/// The least time between the starts of two links that close before the
/// sender's first record, so that a computer that is off is not hammered.
const RECONNECT_MS: f64 = 2000.0;

/// How long the page waits, in milliseconds, before its next link, after
/// one that lasted `lasted` milliseconds closed, with `failed` links in a
/// row closed before the sender's first record, and `ever_connected` once
/// one brought it: none for a way not tried yet, a moment after a link that
/// worked, and otherwise what is left of `RECONNECT_MS` since the link
/// that failed started. A link given up after 3 s without an answer waited
/// long enough: the next starts at once, not 2 s later, which held a
/// phone's first picture back.
pub fn wait_before_next(failed: u32, ever_connected: bool, lasted: f64) -> i32 {
    let wait = match (failed, ever_connected) {
        (0, false) => 0.0,
        (0, true) => RECONNECT_SOON_MS,
        _ if lasted.is_finite() => (RECONNECT_MS - lasted.max(0.0)).max(0.0),
        _ => RECONNECT_MS,
    };
    wait.round() as i32
}

/// One route to the computer: its WebTransport address, and whether it is a
/// USB link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub url: String,
    pub usb: bool,
}

/// The routes to one computer, the one tried now, and how many failed
/// in a row.
#[derive(Debug, Clone, PartialEq)]
pub struct Routes {
    routes: Vec<Route>,
    at: usize,
    failed: usize,
    /// The fingerprints of the certificates the computer may present.
    pub hashes: Vec<Vec<u8>>,
}

impl Routes {
    /// The routes `fragment` names, with or without the `#`; `None` if it
    /// names no computer. Addresses of USB links that are not addresses
    /// are passed over.
    pub fn from_fragment(fragment: &str) -> Option<Self> {
        let (network, hashes) = sender_from_fragment(fragment)?;
        let fragment = fragment.strip_prefix('#').unwrap_or(fragment);
        let usb = fragment
            .split('&')
            .filter_map(|pair| pair.strip_prefix("u="))
            .flat_map(|list| list.split(','))
            .filter(|a| plain_address(a))
            .take(MOST_USB)
            .map(|a| Route {
                url: format!("https://{a}/link"),
                usb: true,
            });
        let mut routes: Vec<Route> = Vec::new();
        // The network's address may be a USB link's too: once, as that.
        for route in usb.chain([Route {
            url: network,
            usb: false,
        }]) {
            if !routes.iter().any(|r| r.url == route.url) {
                routes.push(route);
            }
        }
        Some(Self {
            routes,
            at: 0,
            failed: 0,
            hashes,
        })
    }

    /// The route tried now.
    pub fn current(&self) -> &Route {
        &self.routes[self.at]
    }

    /// How many routes there are: at least one.
    pub fn count(&self) -> usize {
        self.routes.len()
    }

    /// A link through the current route closed before the computer answered:
    /// the next route is tried. True once each route failed in turn.
    pub fn failed(&mut self) -> bool {
        self.failed += 1;
        self.at = (self.at + 1) % self.routes.len();
        self.failed % self.routes.len() == 0
    }

    /// The computer answered through the current route.
    pub fn answered(&mut self) {
        self.failed = 0;
    }

    /// While linked through the network, the USB link to try, if there is
    /// one: its index and address.
    pub fn better(&self) -> Option<(usize, &Route)> {
        if self.current().usb {
            return None;
        }
        self.routes.iter().enumerate().find(|(_, w)| w.usb)
    }

    /// Takes route `index` from now on.
    pub fn take(&mut self, index: usize) {
        if index < self.routes.len() {
            self.at = index;
            self.failed = 0;
        }
    }
}

/// True if `address` is a host and port as the fragment names them.
fn plain_address(address: &str) -> bool {
    let allowed = |c: char| c.is_ascii_alphanumeric() || ".:-[]".contains(c);
    !address.is_empty() && address.contains(':') && address.chars().all(allowed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

    fn urls(routes: &Routes) -> Vec<(&str, bool)> {
        routes
            .routes
            .iter()
            .map(|w| (w.url.as_str(), w.usb))
            .collect()
    }

    #[test]
    fn usb_links_come_before_the_network() {
        let fragment =
            format!("#v=0&a=192.168.1.5:7421&h={HASH}&u=10.55.0.2:7421,192.168.42.37:7421");
        let routes = Routes::from_fragment(&fragment).unwrap();
        assert_eq!(
            urls(&routes),
            [
                ("https://10.55.0.2:7421/link", true),
                ("https://192.168.42.37:7421/link", true),
                ("https://192.168.1.5:7421/link", false),
            ]
        );
        assert_eq!(routes.hashes, vec![vec![0; 32]]);
        assert!(routes.current().usb);
        // Without USB links, as fragments always were.
        let plain = Routes::from_fragment(&format!("v=0&a=192.168.1.5:7421&h={HASH}")).unwrap();
        assert_eq!(urls(&plain), [("https://192.168.1.5:7421/link", false)]);
        assert_eq!(plain.better(), None);
    }

    #[test]
    fn odd_usb_addresses_are_passed_over_and_each_comes_once() {
        let fragment = format!(
            "v=0&a=10.55.0.2:7421&h={HASH}&u=10.55.0.2:7421,evil.example/x:1,,nohost,\
             10.0.0.1:1,10.0.0.2:1,10.0.0.3:1,10.0.0.4:1"
        );
        let routes = Routes::from_fragment(&fragment).unwrap();
        // The network's address is a USB link's: once, as a USB link.
        assert_eq!(
            urls(&routes),
            [
                ("https://10.55.0.2:7421/link", true),
                ("https://10.0.0.1:1/link", true),
                ("https://10.0.0.2:1/link", true),
                ("https://10.0.0.3:1/link", true),
            ]
        );
        assert_eq!(
            Routes::from_fragment(&format!("v=1&a=x:1&h={HASH}&u=y:1")),
            None
        );
    }

    #[test]
    fn links_that_fail_start_two_seconds_apart_at_most() {
        // A route not tried yet: at once; after a link that worked: soon.
        assert_eq!(wait_before_next(0, false, 1_500.0), 0);
        assert_eq!(wait_before_next(0, true, 40_000.0), 300);
        // Refused at once: the rest of 2 s.
        assert_eq!(wait_before_next(1, false, 30.0), 1_970);
        // Given up after 1.5 s: 0.5 s more, not 2 s.
        assert_eq!(wait_before_next(1, false, 1_500.0), 500);
        // Given up after both tries: at once.
        assert_eq!(wait_before_next(2, true, 3_000.0), 0);
        assert_eq!(wait_before_next(1, false, f64::NAN), 2_000);
        assert_eq!(wait_before_next(1, false, -5.0), 2_000);
    }

    #[test]
    fn a_route_that_fails_gives_way_to_the_next() {
        let fragment = format!("v=0&a=192.168.1.5:7421&h={HASH}&u=10.55.0.2:7421");
        let mut routes = Routes::from_fragment(&fragment).unwrap();
        assert!(!routes.failed(), "the network is still to try");
        assert_eq!(routes.current().url, "https://192.168.1.5:7421/link");
        assert!(routes.failed(), "both failed");
        assert!(routes.current().usb, "the cable again");
        routes.failed();
        routes.answered();
        // Linked through the network: the cable is worth trying.
        assert_eq!(routes.better().map(|(i, w)| (i, w.usb)), Some((0, true)));
        routes.take(0);
        assert!(routes.current().usb);
        assert_eq!(routes.better(), None);
        assert!(
            !routes.failed(),
            "a failure after an answer starts a new round"
        );
        routes.take(7);
        assert!(!routes.current().usb, "no such route: unchanged");
    }
}
