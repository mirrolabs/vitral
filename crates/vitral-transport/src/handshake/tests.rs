// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use vitral_proto::Message;

use super::*;
use crate::kem;

/// Runs two handshakes against each other, passing records back and
/// forth; returns both sessions, or the first error.
fn run(
    sender_trust: &mut TrustStore,
    receiver_trust: &mut TrustStore,
    code_typed: &str,
) -> io::Result<(Session, Session, Option<String>)> {
    let sender_id = Identity::generate()?;
    let receiver_id = Identity::generate()?;
    let mut s = Handshake::new(Side::Sender, &sender_id, "pc", None)?;
    let mut r = Handshake::new(Side::Receiver, &receiver_id, "tablet", None)?;
    let mut shown = None;
    let (mut s_done, mut r_done) = (false, false);
    for _ in 0..20 {
        for record in s.take_output() {
            match r.receive(&record, receiver_trust)? {
                Status::ShowCode(code) => shown = Some(code),
                Status::Established => r_done = true,
                _ => {}
            }
        }
        for record in r.take_output() {
            match s.receive(&record, sender_trust)? {
                Status::NeedsCode => {
                    // The user reads the receiver's code, or types another.
                    let code = if code_typed.is_empty() {
                        shown.clone().unwrap_or_default()
                    } else {
                        code_typed.to_owned()
                    };
                    s.enter_code(&code)?;
                }
                Status::Established => s_done = true,
                _ => {}
            }
        }
        if s_done && r_done {
            break;
        }
    }
    let (s_session, s_peer, s_key) = s.finish()?;
    let (r_session, r_peer, r_key) = r.finish()?;
    if s_peer.paired_now {
        sender_trust.add(s_key, Side::Receiver, &s_peer.name)?;
        receiver_trust.add(r_key, Side::Sender, &r_peer.name)?;
    }
    Ok((s_session, r_session, shown))
}

#[test]
fn pairing_and_messages_without_io() {
    let (mut st, mut rt) = (TrustStore::in_memory(), TrustStore::in_memory());
    let (mut s, mut r, shown) = run(&mut st, &mut rt, "").unwrap();
    assert!(shown.is_some_and(|c| c.len() == 6));
    // A message larger than one record arrives whole.
    let big = Message::CursorShape {
        name: "text".into(),
    };
    for msg in [big.clone(), big] {
        for record in s.sealer.seal(&msg).unwrap() {
            r.opener.push(&record).unwrap();
        }
        assert_eq!(r.opener.next_message().unwrap(), Some(msg));
    }
    assert_eq!(r.opener.next_message().unwrap(), None);
}

#[test]
fn a_wrong_code_is_refused_without_io() {
    let (mut st, mut rt) = (TrustStore::in_memory(), TrustStore::in_memory());
    let err = run(&mut st, &mut rt, "000000").err().unwrap();
    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(st.peers().count(), 0);
}

#[test]
fn a_device_paired_in_one_role_is_not_trusted_in_the_other() {
    let (pc, tablet) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    // Each trusts the other, but as the peer of the opposite direction.
    let (mut st, mut rt) = (TrustStore::in_memory(), TrustStore::in_memory());
    st.add(tablet.public_key(), Side::Sender, "tablet").unwrap();
    rt.add(pc.public_key(), Side::Receiver, "pc").unwrap();
    let mut s = Handshake::new(Side::Sender, &pc, "pc", None).unwrap();
    let mut r = Handshake::new(Side::Receiver, &tablet, "tablet", None).unwrap();
    let mut asked = false;
    for _ in 0..4 {
        for record in s.take_output() {
            asked |= matches!(r.receive(&record, &rt).unwrap(), Status::ShowCode(_));
        }
        for record in r.take_output() {
            s.receive(&record, &st).unwrap();
        }
    }
    assert!(asked, "the devices must pair again in these roles");
}

#[test]
fn pairing_is_refused_while_paused_and_names_are_cleaned() {
    let (mut st, mut rt) = (TrustStore::in_memory(), TrustStore::in_memory());
    for _ in 0..3 {
        rt.pairing_failed();
    }
    let err = run(&mut st, &mut rt, "").err().unwrap();
    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    assert!(err.to_string().contains("paused"), "{err}");
    // Paired devices are not held back by the pause.
    let (mut st, mut rt) = (TrustStore::in_memory(), TrustStore::in_memory());
    run(&mut st, &mut rt, "").unwrap();
    assert_eq!(clean_name("a\u{1b}[31mb\n"), "a[31mb");
    // A name holds no words of another log line, such as a page's address.
    let page = "x: open https://example.com/";
    assert_eq!(
        clean_name(page),
        "x\u{2236} open https\u{2236}//example.com/"
    );
}

/// A sender and a receiver that have just met, without I/O.
fn pair() -> (Handshake, Handshake) {
    let (pc, tablet) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let s = Handshake::new(Side::Sender, &pc, "pc", None).unwrap();
    let r = Handshake::new(Side::Receiver, &tablet, "tablet", None).unwrap();
    (s, r)
}

#[test]
fn the_noise_messages_carry_ml_kem_and_have_the_sizes_of_the_spec() {
    let trust = TrustStore::in_memory();
    let (mut s, mut r) = pair();
    let lens = |records: &[Vec<u8>]| records.iter().map(Vec::len).collect::<Vec<_>>();
    // e, then the encapsulation key and its tag: in a psk handshake `e`
    // gives a key, but one made from public values only.
    let first = s.take_output();
    assert_eq!(lens(&first), [32 + kem::ENCAPSULATION_KEY_LEN + 16]);
    r.receive(&first[0], &trust).unwrap();
    // e, s and its tag, then the ciphertext and its tag.
    let second = r.take_output();
    assert_eq!(lens(&second), [32 + 48 + kem::CIPHERTEXT_LEN + 16]);
    s.receive(&second[0], &trust).unwrap();
    // s and its tag, and the tag of an empty payload; then the trust
    // message.
    let third = s.take_output();
    assert_eq!(third[0].len(), 48 + 16);
    r.receive(&third[0], &trust).unwrap();
    assert_eq!(s.hash, r.hash);
    assert_eq!(s.hash.len(), 32);
}

/// Runs the Noise messages, `tamper` changing message 1 or 2 on its way
/// (it is given the message's number); the error of the first side that
/// refuses, if one does.
fn tampered(tamper: impl Fn(usize, &mut Vec<u8>)) -> Option<io::Error> {
    let trust = TrustStore::in_memory();
    let (mut s, mut r) = pair();
    let mut first = s.take_output().remove(0);
    tamper(1, &mut first);
    if let Err(e) = r.receive(&first, &trust) {
        return Some(e);
    }
    let mut second = r.take_output().remove(0);
    tamper(2, &mut second);
    if let Err(e) = s.receive(&second, &trust) {
        return Some(e);
    }
    let third = s.take_output().remove(0);
    r.receive(&third, &trust).err()
}

/// A first message as another program could make it, with `payload` in
/// place of the encapsulation key.
fn forged_first(payload: &[u8]) -> Vec<u8> {
    let id = Identity::generate().unwrap();
    let mut hs = snow::Builder::new(PARAMS.parse().unwrap())
        .local_private_key(&id.private)
        .unwrap()
        .build_initiator()
        .unwrap();
    let mut out = vec![0u8; MAX_RECORD];
    let n = hs.write_message(payload, &mut out).unwrap();
    out.truncate(n);
    out
}

#[test]
fn a_tampered_ml_kem_payload_fails_the_handshake() {
    assert!(tampered(|_, _| {}).is_none(), "untouched, it completes");
    // Any byte of the encapsulation key, or of the ciphertext.
    for at in [32, 32 + 700, 32 + kem::ENCAPSULATION_KEY_LEN - 1] {
        let flip = |n: usize, m: &mut Vec<u8>| {
            if n == 1 {
                m[at] ^= 0x01;
            }
        };
        assert!(tampered(flip).is_some(), "byte {at} of message 1");
    }
    let flip = |n: usize, m: &mut Vec<u8>| {
        if n == 2 {
            let at = m.len() - 17;
            m[at] ^= 0x80;
        }
    };
    assert!(tampered(flip).is_some(), "message 2");
    // Well sealed, but a key cut short, or one out of range, is refused
    // without a panic.
    let trust = TrustStore::in_memory();
    let short = forged_first(&[7; 100]);
    let err = pair().1.receive(&short, &trust).unwrap_err();
    assert!(err.to_string().contains("post-quantum key"), "{err}");
    let invalid = forged_first(&[0xff; kem::ENCAPSULATION_KEY_LEN]);
    let err = pair().1.receive(&invalid, &trust).unwrap_err();
    assert!(
        err.to_string().contains("post-quantum key is invalid"),
        "{err}"
    );
    // A first message without a key, as the handshake before ML-KEM sent.
    assert!(pair().1.receive(&forged_first(&[]), &trust).is_err());
}

#[test]
fn opener_rejects_oversized_records_and_exhausted_nonces() {
    let (mut st, mut rt) = (TrustStore::in_memory(), TrustStore::in_memory());
    let (mut s, mut r, _) = run(&mut st, &mut rt, "").unwrap();
    // Oversized record rejected before decryption.
    let huge = vec![0u8; MAX_RECORD + 1];
    assert_eq!(
        r.opener.push(&huge).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    // Nonce u64::MAX - 1 cannot advance to u64::MAX (Noise §11.1).
    s.sealer.nonce = u64::MAX - 1;
    let msg = Message::CursorShape {
        name: "default".into(),
    };
    assert_eq!(
        s.sealer.seal(&msg).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    r.opener.nonce = u64::MAX - 1;
    assert_eq!(
        r.opener.push(&[0u8; 32]).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
}
