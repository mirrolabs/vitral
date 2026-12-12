// SPDX-License-Identifier: AGPL-3.0-only
//! Where the receiver page comes from, and the QR code that opens it
//! (docs/browser-link.md).
//!
//! The QR code opens the page with the sender's address and certificate
//! fingerprints in the fragment of its address, the part after `#`, which
//! browsers never send to the website:
//!
//! ```text
//! https://vitral.sh/receiver/#v=0&a=192.168.1.5:7421&h=<fingerprint>,<fingerprint>
//! ```
//!
//! Fingerprints are the SHA-256 of each certificate, in unpadded base64url.
//! The sender's addresses on USB links, if it has any, follow in `u`
//! (`&u=10.55.0.2:7421,...`): the page tries them first (docs/usb.md).

use std::net::SocketAddr;

use qrcode::render::unicode::Dense1x2;
use qrcode::QrCode;

use crate::base64url;

/// The address that opens `page` and connects it to the sender at
/// `sender`, whose certificates have these fingerprints, or at `usb`, its
/// addresses on USB links, which the page tries first.
pub fn page_url(
    page: &str,
    sender: SocketAddr,
    usb: &[SocketAddr],
    fingerprints: &[[u8; 32]],
) -> String {
    let hashes: Vec<String> = fingerprints.iter().map(|f| base64url(f)).collect();
    let page = page.split('#').next().unwrap_or(page);
    let mut url = format!("{page}#v=0&a={sender}&h={}", hashes.join(","));
    if !usb.is_empty() {
        let usb: Vec<String> = usb.iter().map(SocketAddr::to_string).collect();
        url.push_str(&format!("&u={}", usb.join(",")));
    }
    url
}

/// The origin of a page's address: scheme, host and port, as browsers send
/// it in requests. `None` if it is not an HTTPS or HTTP address.
pub fn origin(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    let default_port = if scheme == "https" { ":443" } else { ":80" };
    let authority = authority.strip_suffix(default_port).unwrap_or(&authority);
    (!authority.is_empty()).then(|| format!("{scheme}://{authority}"))
}

/// The origins a sender whose page is at `page` accepts WebTransport
/// sessions from: the page's own. `None` if `page` is not an HTTPS or HTTP
/// address.
pub fn page_origins(page: &str) -> Option<Vec<String>> {
    Some(vec![origin(page)?])
}

/// `text` as a QR code drawn with characters, two rows of modules per line,
/// for terminals with light text on a dark background.
pub fn qr_code(text: &str) -> Option<String> {
    let code = QrCode::new(text.as_bytes()).ok()?;
    Some(
        code.render::<Dense1x2>()
            .dark_color(Dense1x2::Light)
            .light_color(Dense1x2::Dark)
            .quiet_zone(true)
            .build(),
    )
}

#[cfg(test)]
mod tests {
    use super::super::DEFAULT_PAGE;
    use super::*;

    #[test]
    fn the_page_address_carries_the_sender_in_its_fragment() {
        let sender: SocketAddr = "192.168.1.5:7421".parse().unwrap();
        let url = page_url(DEFAULT_PAGE, sender, &[], &[[0; 32], [0xff; 32]]);
        let (page, fragment) = url.split_once('#').unwrap();
        assert_eq!(page, DEFAULT_PAGE);
        assert_eq!(
            fragment,
            format!("v=0&a=192.168.1.5:7421&h={},{}", "A".repeat(43), {
                let mut s = "_".repeat(42);
                s.push('8');
                s
            })
        );
        assert!(qr_code(&url).is_some());
    }

    #[test]
    fn addresses_on_usb_links_follow_in_the_fragment() {
        let sender: SocketAddr = "192.168.1.5:7421".parse().unwrap();
        let usb: Vec<SocketAddr> = ["10.55.0.2:7421", "192.168.42.37:7421"]
            .iter()
            .map(|a| a.parse().unwrap())
            .collect();
        let url = page_url(DEFAULT_PAGE, sender, &usb, &[[0; 32]]);
        let fragment = url.split_once('#').unwrap().1;
        assert!(
            fragment.starts_with("v=0&a=192.168.1.5:7421&h="),
            "{fragment}"
        );
        assert!(
            fragment.ends_with("&u=10.55.0.2:7421,192.168.42.37:7421"),
            "{fragment}"
        );
    }

    #[test]
    fn origins_are_scheme_host_and_port() {
        assert_eq!(origin(DEFAULT_PAGE).as_deref(), Some("https://vitral.sh"));
        assert_eq!(
            origin("HTTPS://Example.org:443/x").as_deref(),
            Some("https://example.org")
        );
        assert_eq!(
            origin("http://127.0.0.1:7421/#a").as_deref(),
            Some("http://127.0.0.1:7421")
        );
        assert_eq!(origin("ftp://example.org/"), None);
        assert_eq!(origin("https:///"), None);
    }

    #[test]
    fn the_project_s_page_is_accepted_from_its_origin() {
        let own = vec!["https://vitral.sh".to_owned()];
        assert_eq!(page_origins(DEFAULT_PAGE), Some(own.clone()));
        assert_eq!(
            page_origins("https://VITRAL.SH:443/receiver/#v=0"),
            Some(own)
        );
    }

    #[test]
    fn a_page_hosted_elsewhere_is_accepted_from_its_origin_only() {
        assert_eq!(
            page_origins("https://screens.example.org/vitral/"),
            Some(vec!["https://screens.example.org".to_owned()])
        );
        assert_eq!(page_origins("local"), None);
    }

    #[test]
    fn new_addresses_name_the_new_host() {
        let sender: SocketAddr = "192.168.1.5:7421".parse().unwrap();
        let url = page_url(DEFAULT_PAGE, sender, &[], &[[0; 32]]);
        assert!(url.starts_with("https://vitral.sh/receiver/#v=0&"), "{url}");
    }
}
