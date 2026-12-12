// SPDX-License-Identifier: AGPL-3.0-only
//! The pairing test vector of the specification (spec/protocol-v0.md,
//! appendix A): SPAKE2 as Vitral runs it, with fixed secrets, so that
//! another implementation can check its own against these bytes.

use rand_core::{CryptoRng, Error, RngCore};
use spake2::{Ed25519Group, Identity, Password, Spake2};

/// A "random" source that always gives the same byte.
struct Fixed(u8);

impl RngCore for Fixed {
    fn next_u32(&mut self) -> u32 {
        u32::from_le_bytes([self.0; 4])
    }
    fn next_u64(&mut self) -> u64 {
        u64::from_le_bytes([self.0; 8])
    }
    fn fill_bytes(&mut self, dest: &mut [u8]) {
        dest.fill(self.0);
    }
    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), Error> {
        dest.fill(self.0);
        Ok(())
    }
}

impl CryptoRng for Fixed {}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn pairing_matches_the_specification() {
    let password = Password::new(b"123456");
    let id_a = Identity::new(b"vitral sender");
    let id_b = Identity::new(b"vitral receiver");
    let (a, msg_a) = Spake2::<Ed25519Group>::start_a_with_rng(&password, &id_a, &id_b, Fixed(1));
    let (b, msg_b) = Spake2::<Ed25519Group>::start_b_with_rng(&password, &id_a, &id_b, Fixed(2));
    let key_a = a.finish(&msg_b).unwrap();
    let key_b = b.finish(&msg_a).unwrap();
    assert_eq!(key_a, key_b);
    assert_eq!(hex(&msg_a), MSG_A);
    assert_eq!(hex(&msg_b), MSG_B);
    assert_eq!(hex(&key_a), KEY);
}

const MSG_A: &str = "4184e9372ffa14b4c3a5d8b1dbb86da69dbd72888b7c39dac0f69d5bc7042cba67";
const MSG_B: &str = "4201ec92963795d4563e7a5e071185fb20b1b8b3e855d5c79cf0518e40797a80a3";
const KEY: &str = "1d3d9f02a3b5ae71993916a9dd6b296118d2bdfe0d2b28bfcfed8495dfde5e88";
