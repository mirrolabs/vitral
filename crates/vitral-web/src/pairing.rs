// SPDX-License-Identifier: AGPL-3.0-only
//! Pairing failures on the page: each guess a sender had at the code shown
//! counts against the pause of pairing, as on a native receiver (spec
//! section 3.1), and the page then waits for its user.

use std::io;

use vitral_transport::handshake::Handshake;
use vitral_transport::identity::TrustStore;

/// Counts a handshake that failed with `error` in `trust`, the page's paired
/// computers; true if the page then waits for its user. A sender that could
/// test the code shown has had one guess: it counts against the pause of
/// pairing ([`TrustStore::pairing_failed`]), and the page does not link
/// again by itself, so that a sender cannot try code after code without
/// the user. Nor does a page refused while pairing is paused.
pub(crate) fn refused(trust: &mut TrustStore, handshake: &Handshake, error: &io::Error) -> bool {
    if handshake.code_tested() {
        trust.pairing_failed();
    }
    let paused =
        error.kind() == io::ErrorKind::PermissionDenied && trust.pairing_paused().is_some();
    handshake.code_tested() || paused
}

#[cfg(test)]
mod tests {
    use vitral_transport::handshake::Status;
    use vitral_transport::identity::Identity;
    use vitral_transport::secure::Side;

    use super::*;

    /// A computer that types a code other than the one the page shows:
    /// the page's handshake, once it failed, and why.
    fn wrong_code(trust: &TrustStore) -> (Handshake, io::Error) {
        let (pc, tablet) = (Identity::generate().unwrap(), Identity::generate().unwrap());
        let mut pc = Handshake::new(Side::Sender, &pc, "pc", None).unwrap();
        let mut page =
            Handshake::new(Side::Receiver, &tablet, "page", Some("123456".into())).unwrap();
        let theirs = TrustStore::in_memory();
        for _ in 0..10 {
            for record in pc.take_output() {
                if let Err(e) = page.receive(&record, trust) {
                    return (page, e);
                }
            }
            for record in page.take_output() {
                // The computer refuses the page's proof in turn.
                if let Ok(Status::NeedsCode) = pc.receive(&record, &theirs) {
                    pc.enter_code("654321").unwrap();
                }
            }
        }
        panic!("the page's handshake did not fail");
    }

    #[test]
    fn a_wrong_code_counts_and_the_page_waits_for_its_user() {
        let mut trust = TrustStore::in_memory();
        for _ in 0..3 {
            assert_eq!(trust.pairing_paused(), None);
            let (page, error) = wrong_code(&trust);
            assert!(page.code_tested(), "{error}");
            assert!(refused(&mut trust, &page, &error));
        }
        assert!(
            trust.pairing_paused().is_some(),
            "three guesses pause pairing"
        );
        // Refused while paused, before any code: it waits for its user too.
        let (page, error) = wrong_code(&trust);
        assert!(!page.code_tested() && error.to_string().contains("paused"));
        assert!(refused(&mut trust, &page, &error));
        // A link lost on the way, with no code tested, is tried again.
        let lost = io::Error::new(io::ErrorKind::ConnectionReset, "lost");
        assert!(!refused(&mut trust, &page, &lost));
    }
}
