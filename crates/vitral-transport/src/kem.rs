// SPDX-License-Identifier: AGPL-3.0-only
//! The post-quantum half of the secure link's handshake (spec section 3.1,
//! step 3): ML-KEM-768 (FIPS 203).
//!
//! The sender puts a fresh encapsulation key in the first Noise message; the
//! receiver encapsulates a secret to it and puts the ciphertext in the
//! second; both mix the 32-byte secret into Noise as the pre-shared key of
//! `XXpsk3`, before the third. The keys of the link then depend on X25519
//! and on ML-KEM: a recording of the link stays sealed unless both are
//! broken.

use std::io;

use ml_kem::array::Array;
use ml_kem::{Decapsulate, DecapsulationKey, EncapsulationKey, KeyExport, MlKem768, B32};
use zeroize::Zeroize;

use crate::handshake::crypto;

/// Bytes of an ML-KEM-768 encapsulation key: the payload of the first
/// Noise message.
pub const ENCAPSULATION_KEY_LEN: usize = 1184;
/// Bytes of an ML-KEM-768 ciphertext: the payload of the second.
pub const CIPHERTEXT_LEN: usize = 1088;
/// Bytes of the secret both peers end with, which Noise takes as its
/// pre-shared key.
pub const SECRET_LEN: usize = 32;
/// Where the secret enters Noise: the `psk` token at the end of the third
/// message (`XXpsk3`).
pub const PSK_LOCATION: usize = 3;

/// The sender's ML-KEM-768 key pair, made for one handshake.
pub struct KeyPair {
    key: DecapsulationKey<MlKem768>,
}

impl KeyPair {
    /// A new key pair, from 64 random bytes.
    pub fn generate() -> io::Result<Self> {
        let mut seed = [0u8; 64];
        crate::random::fill(&mut seed)?;
        let pair = Self::from_seed(&seed);
        seed.zeroize();
        Ok(pair)
    }

    /// The key pair FIPS 203 derives from `seed`, the 32 bytes of `d` then
    /// the 32 of `z` (`ML-KEM.KeyGen_internal(d, z)`). Only tests choose
    /// it.
    pub fn from_seed(seed: &[u8; 64]) -> Self {
        Self {
            key: DecapsulationKey::from_seed(Array::from(*seed)),
        }
    }

    /// The encapsulation key, for the peer: [`ENCAPSULATION_KEY_LEN`] bytes.
    pub fn public(&self) -> Vec<u8> {
        self.key.encapsulation_key().to_bytes().to_vec()
    }

    /// The secret the peer encapsulated in `ciphertext`. A ciphertext that
    /// was tampered with gives another secret, which the handshake then
    /// refuses, as FIPS 203 rejects implicitly.
    pub fn decapsulate(&self, ciphertext: &[u8]) -> io::Result<[u8; SECRET_LEN]> {
        let ciphertext = Array::try_from(ciphertext)
            .map_err(|_| crypto("the peer's post-quantum ciphertext has the wrong length"))?;
        Ok(self.key.decapsulate(&ciphertext).into())
    }
}

/// Encapsulates a new random secret to the peer's encapsulation `key`:
/// the ciphertext to send, and the secret.
pub fn encapsulate(key: &[u8]) -> io::Result<(Vec<u8>, [u8; SECRET_LEN])> {
    let mut m = [0u8; 32];
    crate::random::fill(&mut m)?;
    let sealed = encapsulate_with(key, &m);
    m.zeroize();
    sealed
}

/// [`encapsulate`] with the randomness `m` given
/// (`ML-KEM.Encaps_internal(ek, m)`). Only tests choose it.
pub fn encapsulate_with(key: &[u8], m: &[u8; 32]) -> io::Result<(Vec<u8>, [u8; SECRET_LEN])> {
    let bytes = Array::try_from(key)
        .map_err(|_| crypto("the peer's post-quantum key has the wrong length"))?;
    // FIPS 203, section 7.2: a key whose coefficients are out of range is
    // refused.
    let key = EncapsulationKey::<MlKem768>::new(&bytes)
        .map_err(|_| crypto("the peer's post-quantum key is invalid"))?;
    let (ciphertext, secret) = key.encapsulate_deterministic(&B32::from(*m));
    Ok((ciphertext.to_vec(), secret.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ends_find_the_same_secret() {
        let pair = KeyPair::generate().unwrap();
        let public = pair.public();
        assert_eq!(public.len(), ENCAPSULATION_KEY_LEN);
        let (ciphertext, secret) = encapsulate(&public).unwrap();
        assert_eq!(ciphertext.len(), CIPHERTEXT_LEN);
        assert_eq!(pair.decapsulate(&ciphertext).unwrap(), secret);
        // Another ciphertext gives another secret.
        let (other, _) = encapsulate(&public).unwrap();
        assert_ne!(pair.decapsulate(&other).unwrap(), secret);
    }

    #[test]
    fn malformed_keys_and_ciphertexts_are_refused_without_panic() {
        let pair = KeyPair::generate().unwrap();
        assert!(encapsulate(&[]).is_err());
        assert!(encapsulate(&pair.public()[1..]).is_err());
        // Every coefficient 0xfff, above the modulus 3329.
        assert!(encapsulate(&[0xff; ENCAPSULATION_KEY_LEN]).is_err());
        assert!(pair.decapsulate(&[0; CIPHERTEXT_LEN - 1]).is_err());
        assert!(pair.decapsulate(&[0; CIPHERTEXT_LEN + 1]).is_err());
        // A well-formed ciphertext nobody made is rejected implicitly: a
        // secret comes out, which matches nothing.
        let (_, secret) = encapsulate(&pair.public()).unwrap();
        assert_ne!(pair.decapsulate(&[0; CIPHERTEXT_LEN]).unwrap(), secret);
    }
}
