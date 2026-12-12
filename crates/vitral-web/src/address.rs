// SPDX-License-Identifier: AGPL-3.0-only
//! The address the page keeps of its computer, the fragment of spec section
//! 3.3 (`v=0&a=<host:port>&h=<fingerprint>,...`), kept up to date with the
//! certificates the computer names ([`vitral_proto::Message::Certificates`]):
//! a page that connects at least once in the weeks the certificates cover
//! never needs a new code.

use vitral_proto::MAX_CERTIFICATES;
use vitral_transport::base64url;

use crate::convert::sender_from_fragment;

/// `fragment` naming `hashes` as the certificates of its computer instead
/// of those it named; `None` if `fragment` names no computer.
pub fn with_certificates(fragment: &str, hashes: &[[u8; 32]]) -> Option<String> {
    sender_from_fragment(fragment)?;
    if hashes.is_empty() {
        return None;
    }
    let fragment = fragment.strip_prefix('#').unwrap_or(fragment);
    let named: Vec<String> = hashes
        .iter()
        .take(MAX_CERTIFICATES)
        .map(|h| base64url(h))
        .collect();
    let pairs: Vec<String> = fragment
        .split('&')
        .map(|pair| match pair.split_once('=') {
            Some(("h", _)) => format!("h={}", named.join(",")),
            _ => pair.to_owned(),
        })
        .collect();
    Some(pairs.join("&"))
}

/// The address to keep when the page is opened with `given` while it kept
/// `kept`: `given`, with the certificates `kept` names besides, when both
/// name the same computer; an address opened from an old code then still
/// reaches it with the newer certificates.
pub fn merged(given: &str, kept: &str) -> String {
    let given_clean = given.strip_prefix('#').unwrap_or(given);
    let (Some((at, first)), Some((kept_at, more))) =
        (sender_from_fragment(given), sender_from_fragment(kept))
    else {
        return given_clean.to_owned();
    };
    if at != kept_at {
        return given_clean.to_owned();
    }
    let mut hashes: Vec<[u8; 32]> = Vec::new();
    for h in first.into_iter().chain(more) {
        if let Ok(h) = <[u8; 32]>::try_from(h.as_slice()) {
            if !hashes.contains(&h) {
                hashes.push(h);
            }
        }
    }
    with_certificates(given, &hashes).unwrap_or_else(|| given_clean.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(fragment: &str) -> Vec<Vec<u8>> {
        sender_from_fragment(fragment).unwrap().1
    }

    #[test]
    fn the_computer_names_its_certificates_and_the_address_keeps_them() {
        let zeros = base64url(&[0; 32]);
        let old = format!("#v=0&a=192.168.1.5:7421&h={zeros}");
        let new = with_certificates(&old, &[[1; 32], [2; 32]]).unwrap();
        assert!(new.starts_with("v=0&a=192.168.1.5:7421&h="), "{new}");
        assert_eq!(named(&new), vec![vec![1; 32], vec![2; 32]]);
        assert_eq!(with_certificates("#v=0&a=x", &[[1; 32]]), None);
        assert_eq!(with_certificates(&old, &[]), None);
        let many = vec![[3; 32]; 40];
        assert_eq!(named(&with_certificates(&old, &many).unwrap()).len(), 16);
    }

    #[test]
    fn an_old_code_of_the_same_computer_keeps_the_newer_certificates() {
        let b = |n: u8| base64url(&[n; 32]);
        let given = format!("v=0&a=10.0.0.2:7421&h={}", b(1));
        let kept = format!("v=0&a=10.0.0.2:7421&h={},{},{}", b(1), b(2), b(3));
        let both = merged(&given, &kept);
        assert_eq!(named(&both), vec![vec![1; 32], vec![2; 32], vec![3; 32]]);
        // Another computer: the code given, as it is.
        let other = format!("v=0&a=10.0.0.9:7421&h={}", b(1));
        assert_eq!(merged(&other, &kept), other);
        assert_eq!(merged(&format!("#{given}"), "nothing"), given);
    }
}
