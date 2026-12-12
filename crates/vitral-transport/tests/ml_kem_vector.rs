// SPDX-License-Identifier: AGPL-3.0-only
//! The handshake test vector of the specification (spec/protocol-v0.md,
//! appendix A): Noise `XXpsk3` with ML-KEM-768 as Vitral runs it, with
//! fixed keys and randomness, so that another implementation can check its
//! own against these bytes.

use sha2::{Digest, Sha256};
use vitral_transport::handshake::MAX_RECORD;
use vitral_transport::kem::{self, KeyPair};
use vitral_transport::secure::PARAMS;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// Writes one Noise message with `payload`; returns it.
fn write(hs: &mut snow::HandshakeState, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; MAX_RECORD];
    let n = hs.write_message(payload, &mut out).unwrap();
    out.truncate(n);
    out
}

/// Reads one Noise message; returns its payload.
fn read(hs: &mut snow::HandshakeState, message: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; MAX_RECORD];
    let n = hs.read_message(message, &mut out).unwrap();
    out.truncate(n);
    out
}

/// A Noise state with these private keys, static and ephemeral.
fn build<'a>(private: &'a [u8; 32], ephemeral: &'a [u8; 32]) -> snow::Builder<'a> {
    snow::Builder::new(PARAMS.parse().unwrap())
        .local_private_key(private)
        .unwrap()
        .fixed_ephemeral_key_for_testing_only(ephemeral)
}

#[test]
fn the_handshake_matches_the_specification() {
    let mut sender = build(&[0x01; 32], &[0x03; 32]).build_initiator().unwrap();
    let mut receiver = build(&[0x02; 32], &[0x04; 32]).build_responder().unwrap();

    // Message 1: the sender's encapsulation key, from d = 32 × 05 and
    // z = 32 × 06.
    let mut seed = [0x05; 64];
    seed[32..].fill(0x06);
    let pair = KeyPair::from_seed(&seed);
    let key = pair.public();
    let first = write(&mut sender, &key);
    assert_eq!(read(&mut receiver, &first), key);

    // Message 2: the ciphertext, encapsulated with m = 32 × 07.
    let (ciphertext, secret) = kem::encapsulate_with(&key, &[0x07; 32]).unwrap();
    receiver.set_psk(kem::PSK_LOCATION, &secret).unwrap();
    let second = write(&mut receiver, &ciphertext);
    assert_eq!(read(&mut sender, &second), ciphertext);
    let decapsulated = pair.decapsulate(&ciphertext).unwrap();
    assert_eq!(decapsulated, secret);
    sender.set_psk(kem::PSK_LOCATION, &decapsulated).unwrap();

    // Message 3: nothing more; the psk is mixed in.
    let third = write(&mut sender, &[]);
    assert!(read(&mut receiver, &third).is_empty());
    assert!(sender.is_handshake_finished() && receiver.is_handshake_finished());
    assert_eq!(sender.get_handshake_hash(), receiver.get_handshake_hash());

    let lens = [first.len(), second.len(), third.len()];
    assert_eq!(lens, [1232, 1184, 64]);
    assert_eq!(hex(&key[..16]), KEY_START);
    assert_eq!(sha256(&key), KEY_SHA256);
    assert_eq!(sha256(&ciphertext), CIPHERTEXT_SHA256);
    assert_eq!(hex(&secret), SECRET);
    assert_eq!(sha256(&first), FIRST_SHA256);
    assert_eq!(sha256(&second), SECOND_SHA256);
    assert_eq!(hex(&third), THIRD);
    assert_eq!(hex(sender.get_handshake_hash()), HASH);

    // The first record after the handshake, the sender's trust message
    // "0pc" with nonce 0, shows the transport keys.
    let transport = sender.into_stateless_transport_mode().unwrap();
    let mut record = vec![0u8; 64];
    let n = transport.write_message(0, b"\x00pc", &mut record).unwrap();
    assert_eq!(hex(&record[..n]), TRUST);
}

const KEY_START: &str = "eda2cc597740bd8c41dc903da59323bc";
const KEY_SHA256: &str = "120bc5fb90583af2dc7046c2aba38df128d8d683ffdc1d98c84d840d42ed6afa";
const CIPHERTEXT_SHA256: &str = "2424e0cd65e4e2921e707e2b72a299bd90f6b408f2bde6307bf08b43b48c2db2";
const SECRET: &str = "f65b1d039885d4af30c30879767d8c9046aa7f1441676b4708f11c810a6c864d";
const FIRST_SHA256: &str = "772f32328a574b05eaab8f62a7baabaf0107bc4e7c36f1c5a0ed044e419024d2";
const SECOND_SHA256: &str = "c006a7962d563cd04c5a54d56339a7bdfe86454d3258264a38f4f95604bd09c6";
const THIRD: &str = "fa687cc9b18c33bb46eacb8f44d144e01beef36f744f6dd97cf2b0b694dafc76c61cb9ac712f5b9dee629eaafbedb4e2881e6e2fc34d9f8440fa2049fc35a90b";
const HASH: &str = "4c0c46e31a94e579fdbab8e0f555a22feeacd79bc67c0f939aa28809fef71b32";
const TRUST: &str = "abae96a2382dca36b2d088b5a6c201cb6aad5e";
