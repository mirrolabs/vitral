// SPDX-License-Identifier: AGPL-3.0-only
//! Unreliable cursor datagram lane for WebTransport (`caps::CURSOR_DATAGRAMS`).
//!
//! Each `CursorMove` travels as a single 37-byte authenticated UDP datagram:
//! `[seq: u64 LE (8 B, explicit nonce + AAD)][ChaCha20-Poly1305(13 B payload) + 16 B tag]`.
//! Because datagrams bypass QUIC stream ordering, packet loss on video/desktop
//! traffic never freezes the pointer; out-of-order or replayed datagrams are
//! dropped immediately in O(1) via monotonic `seq`.

use std::io;

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use vitral_proto::Message;

/// Key length in bytes ([`crate::new_lane_key`]).
pub const KEY_LEN: usize = crate::LANE_KEY_LEN;
/// Monotonic sequence number prefix in bytes.
const HEADER: usize = 8;
/// Plaintext `CursorMove` payload (spec §5.9.1): `output: u16, x: i32, y: i32,
/// visible: u8`, then two zero padding bytes.
const PAYLOAD: usize = 13;
/// Poly1305 authentication tag length.
const TAG: usize = 16;
/// Fixed wire size of one sealed cursor datagram.
pub const RECORD_LEN: usize = HEADER + PAYLOAD + TAG;

/// Sending end of the unreliable cursor datagram lane.
pub trait CursorDatagramLink: Send {
    /// Sends one sealed cursor datagram without blocking on stream flow control.
    fn send_datagram(&self, record: &[u8]) -> io::Result<()>;
}

fn nonce(seq: u64) -> Nonce {
    let mut n = [0u8; 12];
    n[0..4].copy_from_slice(b"CUR\0");
    n[4..12].copy_from_slice(&seq.to_le_bytes());
    Nonce::from(n)
}

fn broken(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("cursor lane: {what}"))
}

/// Seals `CursorMove` messages into 37-byte authenticated datagrams.
pub struct CursorSealer {
    cipher: ChaCha20Poly1305,
    seq: u64,
}

impl CursorSealer {
    pub fn new(key: &[u8; KEY_LEN]) -> Self {
        Self {
            cipher: ChaCha20Poly1305::new(Key::from_slice(key)),
            seq: 1,
        }
    }

    /// Seals `msg` (`Message::CursorMove`) into a fixed-size datagram.
    pub fn seal(&mut self, msg: &Message) -> io::Result<[u8; RECORD_LEN]> {
        let Message::CursorMove {
            output,
            x,
            y,
            visible,
        } = *msg
        else {
            return Err(broken("only cursor moves travel as datagrams"));
        };
        let seq = self.seq;
        self.seq = self
            .seq
            .checked_add(1)
            .ok_or_else(|| broken("cursor sequence exhausted"))?;
        let header = seq.to_le_bytes();
        let mut plain = [0u8; PAYLOAD];
        plain[0..2].copy_from_slice(&output.to_le_bytes());
        plain[2..6].copy_from_slice(&x.to_le_bytes());
        plain[6..10].copy_from_slice(&y.to_le_bytes());
        plain[10] = u8::from(visible);
        let sealed = self
            .cipher
            .encrypt(
                &nonce(seq),
                Payload {
                    msg: &plain,
                    aad: &header,
                },
            )
            .map_err(|_| broken("sealing failed"))?;
        let mut record = [0u8; RECORD_LEN];
        record[..HEADER].copy_from_slice(&header);
        record[HEADER..].copy_from_slice(&sealed);
        Ok(record)
    }
}

/// Opens and deduplicates unreliable cursor datagrams on the receiver.
#[derive(Default)]
pub struct CursorOpener {
    cipher: Option<ChaCha20Poly1305>,
    last_seq: u64,
}

impl CursorOpener {
    /// Installs the fresh session key delivered in `Message::CursorLane`.
    pub fn install(&mut self, key: &[u8; KEY_LEN]) {
        self.cipher = Some(ChaCha20Poly1305::new(Key::from_slice(key)));
        self.last_seq = 0;
    }

    /// Clears key state on reconnect.
    pub fn clear(&mut self) {
        self.cipher = None;
        self.last_seq = 0;
    }

    /// Authenticates one datagram; returns `None` for stale, out-of-order,
    /// corrupt, or unauthenticated datagrams without disturbing the reliable link.
    pub fn open(&mut self, record: &[u8]) -> Option<Message> {
        if record.len() != RECORD_LEN {
            return None;
        }
        let cipher = self.cipher.as_ref()?;
        let (header, sealed) = record.split_at(HEADER);
        let seq = u64::from_le_bytes(header.try_into().ok()?);
        if seq <= self.last_seq {
            return None;
        }
        let plain = cipher
            .decrypt(
                &nonce(seq),
                Payload {
                    msg: sealed,
                    aad: header,
                },
            )
            .ok()?;
        if plain.len() != PAYLOAD || plain[10] > 1 || plain[11] != 0 || plain[12] != 0 {
            return None;
        }
        let output = u16::from_le_bytes([plain[0], plain[1]]);
        let x = i32::from_le_bytes([plain[2], plain[3], plain[4], plain[5]]);
        let y = i32::from_le_bytes([plain[6], plain[7], plain[8], plain[9]]);
        self.last_seq = seq;
        Some(Message::CursorMove {
            output,
            x,
            y,
            visible: plain[10] != 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::hex;

    /// The test vector of the specification, section 5.9.1.
    #[test]
    fn seals_the_specification_test_vector() {
        let key: [u8; KEY_LEN] = std::array::from_fn(|i| i as u8);
        let mut sealer = CursorSealer::new(&key);
        let moves = [(100, 200, true), (-5, 7, false)];
        let records: Vec<String> = moves
            .iter()
            .map(|&(x, y, visible)| {
                let m = Message::CursorMove {
                    output: 0,
                    x,
                    y,
                    visible,
                };
                hex(&sealer.seal(&m).unwrap())
            })
            .collect();
        assert_eq!(
            records,
            [
                "0100000000000000e9afb18815e7b1be55485d21dfb6200ea3ecaaed0b716a3e1a4101a363",
                "0200000000000000a587a335d223ad202d3a6ded7cb5034889b3434af73c24d870ffc357c2",
            ]
        );
    }

    #[test]
    fn round_trips_cursor_moves_and_drops_stale_reordered_and_tampered() {
        let key = [0x42u8; KEY_LEN];
        let mut sealer = CursorSealer::new(&key);
        let mut opener = CursorOpener::default();

        let m1 = Message::CursorMove {
            output: 0,
            x: -12,
            y: 720,
            visible: true,
        };
        let m2 = Message::CursorMove {
            output: 1,
            x: 1920,
            y: 1080,
            visible: false,
        };
        let r1 = sealer.seal(&m1).unwrap();
        let r2 = sealer.seal(&m2).unwrap();
        assert_eq!(r1.len(), RECORD_LEN);

        // Before key is installed, datagrams are safely ignored.
        assert_eq!(opener.open(&r1), None);

        opener.install(&key);
        // Newer datagram arrives first (UDP reordering).
        assert_eq!(opener.open(&r2), Some(m2.clone()));
        // Stale older datagram is silently dropped instead of jumping backward.
        assert_eq!(opener.open(&r1), None);
        // Replay of the same datagram is dropped.
        assert_eq!(opener.open(&r2), None);

        // Tampered ciphertext or sequence number is dropped without advancing state.
        let m3 = Message::CursorMove {
            output: 0,
            x: 500,
            y: 300,
            visible: true,
        };
        let mut r3 = sealer.seal(&m3).unwrap();
        r3[HEADER + 2] ^= 0xff;
        assert_eq!(opener.open(&r3), None);
        // Valid subsequent datagram still opens cleanly.
        let m4 = Message::CursorMove {
            output: 0,
            x: 501,
            y: 301,
            visible: true,
        };
        let r4 = sealer.seal(&m4).unwrap();
        assert_eq!(opener.open(&r4), Some(m4));
        // Wrong length is rejected.
        assert_eq!(opener.open(&r4[..10]), None);
    }

    #[test]
    fn rejects_non_cursor_move_messages() {
        let mut sealer = CursorSealer::new(&[1u8; KEY_LEN]);
        assert!(sealer
            .seal(&Message::CursorShape {
                name: "default".into()
            })
            .is_err());
    }
}
