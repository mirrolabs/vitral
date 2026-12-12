// SPDX-License-Identifier: AGPL-3.0-only
//! The audio lane (specification, section 5.18.1): on a WebTransport link
//! where `AUDIO_LANE` was negotiated, the sender's audio packets travel on
//! a QUIC stream of their own, sent before the pictures, so that they never
//! wait behind them.
//!
//! The lane is outside the Noise session of the link, so it is sealed on
//! its own: each `AudioStart`, sent inside the session, carries a fresh
//! random key ([`crate::new_lane_key`]), and the packets that follow travel
//! in records sealed with ChaCha20-Poly1305 under it, numbered by an
//! implicit counter that starts again at each key. Each record names, in the clear, the `AudioStart`
//! whose key seals it, so that a receiver tells the records of a new stream,
//! which may arrive before its `AudioStart`, from those of the stream
//! before.
//!
//! The lane stream: the preamble `VTRLAUD1`, then records, each preceded by
//! its length (`u16`): the number of the start (`u32`), then the sealed
//! `AudioPacket` and its 16-byte tag.
//!
//! The link's own records are sealed by [`crate::handshake::Sealer`]; the
//! cursor moves' datagrams by [`crate::cursor_lane::CursorSealer`].

use std::io;

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use vitral_proto::{Message, AUDIO_PACKET_HEADER, MAX_AUDIO_PACKET};

/// First bytes of the lane.
pub const PREAMBLE: [u8; 8] = *b"VTRLAUD1";
/// Bytes of a key.
pub const KEY_LEN: usize = crate::LANE_KEY_LEN;
/// Record header: the index of the `AudioStart` that keyed the stream
/// (`u32`, little-endian), in clear and authenticated as associated data.
const HEADER: usize = 4;
/// The authentication tag.
const TAG: usize = 16;
/// The longest record: its header, the longest `AudioPacket` and the tag.
pub const MAX_RECORD: usize = HEADER + AUDIO_PACKET_HEADER + MAX_AUDIO_PACKET + TAG;
/// The shortest: an `AudioPacket` of one byte.
const MIN_RECORD: usize = HEADER + AUDIO_PACKET_HEADER + 1 + TAG;
/// Maximum unframed bytes buffered in [`Records`] before rejecting a runaway feed.
const MAX_PENDING_BYTES: usize = 256 * 1024;

/// The sending end of a lane, as a transport gives it to the sender.
pub trait AudioLaneLink: Send {
    /// Opens the lane's stream if it is not open yet, and writes its
    /// preamble. An error means the link has no lane: the sound stays on
    /// the link.
    fn open(&mut self) -> io::Result<()>;
    /// Writes one record, preceded by its length, and pushes it out,
    /// without waiting.
    fn write_record(&mut self, record: &[u8]) -> io::Result<()>;
    /// True while the lane holds all it may: the next record is not
    /// written, and the sender drops its packet, before sealing it.
    fn full(&self) -> bool {
        false
    }
}

fn broken(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("audio lane: {what}"))
}

/// The nonce of record `counter`: four zero bytes, then the counter
/// (`u64`, little-endian), as Noise forms the nonces of ChaChaPoly.
fn nonce(counter: u64) -> Nonce {
    let mut n = [0u8; 12];
    n[4..].copy_from_slice(&counter.to_le_bytes());
    Nonce::from(n)
}

/// Seals the packets of one stream: the one `AudioStart` number `start`
/// began, under its key.
pub struct AudioSealer {
    start: u32,
    cipher: ChaCha20Poly1305,
    counter: u64,
}

impl AudioSealer {
    /// The sealer of the stream of start `start` (0 for the first start with
    /// a key on the link, one more for each after it), with its `key`.
    pub fn new(start: u32, key: &[u8; KEY_LEN]) -> Self {
        Self {
            start,
            cipher: ChaCha20Poly1305::new(Key::from_slice(key)),
            counter: 0,
        }
    }

    /// The record that carries `msg`, an `AudioPacket`, without its length.
    pub fn seal(&mut self, msg: &Message) -> io::Result<Vec<u8>> {
        if !matches!(msg, Message::AudioPacket { .. }) {
            return Err(broken("only audio packets travel on the lane"));
        }
        let next = self
            .counter
            .checked_add(1)
            .ok_or_else(|| broken("counter exhausted"))?;
        let header = self.start.to_le_bytes();
        let sealed = self
            .cipher
            .encrypt(
                &nonce(self.counter),
                Payload {
                    msg: &vitral_proto::encode(msg),
                    aad: &header,
                },
            )
            .map_err(|_| broken("sealing failed"))?;
        self.counter = next;
        let mut record = Vec::with_capacity(HEADER + sealed.len());
        record.extend_from_slice(&header);
        record.extend_from_slice(&sealed);
        Ok(record)
    }
}

/// Opens the records of a lane, with the keys the `AudioStart`s of the
/// link carry.
#[derive(Default)]
pub struct AudioOpener {
    /// Starts with a key received so far.
    keys: u32,
    /// The key of the last of them, while its stream lasts.
    current: Option<ChaCha20Poly1305>,
    /// The start the last record named, and how many records named it.
    seen: Option<(u32, u64)>,
}

impl AudioOpener {
    /// An `AudioStart` arrived on the link: with a key, its packets come on
    /// the lane from now on; without one, on the link.
    pub fn start(&mut self, key: Option<&[u8; KEY_LEN]>) {
        self.current = key.map(|k| ChaCha20Poly1305::new(Key::from_slice(k)));
        if key.is_some() {
            self.keys = self.keys.wrapping_add(1);
        }
    }

    /// Opens one record of the lane. `None`: a record of a stream that
    /// ended, or of one whose start has not arrived yet, dropped. An error
    /// means the lane cannot be trusted: the link closes.
    pub fn open(&mut self, record: &[u8]) -> io::Result<Option<Message>> {
        if !(MIN_RECORD..=MAX_RECORD).contains(&record.len()) {
            return Err(broken("a record of a wrong length"));
        }
        let (header, sealed) = record.split_at(HEADER);
        let start = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
        let counter = match self.seen {
            Some((seen, count)) if seen == start => count,
            Some((seen, _)) if start < seen => return Err(broken("a start went back")),
            _ => 0,
        };
        let next = counter
            .checked_add(1)
            .ok_or_else(|| broken("counter exhausted"))?;
        self.seen = Some((start, next));
        let Some(cipher) = self
            .current
            .as_ref()
            .filter(|_| start.wrapping_add(1) == self.keys)
        else {
            return Ok(None);
        };
        let plain = cipher
            .decrypt(
                &nonce(counter),
                Payload {
                    msg: sealed,
                    aad: header,
                },
            )
            .map_err(|_| broken("a record that does not open"))?;
        match vitral_proto::decode(&plain) {
            Ok(msg @ Message::AudioPacket { .. }) => Ok(Some(msg)),
            _ => Err(broken("a record that is not an audio packet")),
        }
    }
}

/// Cuts the bytes of a lane, as they arrive, into its records.
#[derive(Default)]
pub struct Records {
    pending: Vec<u8>,
    /// True once the preamble was checked.
    preamble: bool,
}

impl Records {
    /// The records that `bytes` completes. An error: not a lane.
    pub fn push(&mut self, bytes: &[u8]) -> io::Result<Vec<Vec<u8>>> {
        if self.pending.len().saturating_add(bytes.len()) > MAX_PENDING_BYTES {
            return Err(broken("audio lane buffer exceeded"));
        }
        self.pending.extend_from_slice(bytes);
        let mut records = Vec::new();
        let mut at = 0;
        if !self.preamble {
            if self.pending.len() < PREAMBLE.len() {
                return Ok(records);
            }
            if self.pending[..PREAMBLE.len()] != PREAMBLE {
                return Err(broken("no preamble"));
            }
            self.preamble = true;
            at = PREAMBLE.len();
        }
        while let [a, b, ..] = self.pending[at..] {
            let len = usize::from(u16::from_le_bytes([a, b]));
            if !(MIN_RECORD..=MAX_RECORD).contains(&len) {
                return Err(broken("a record of a wrong length"));
            }
            let Some(record) = self.pending.get(at + 2..at + 2 + len) else {
                break;
            };
            records.push(record.to_vec());
            at += 2 + len;
        }
        self.pending.drain(..at);
        Ok(records)
    }
}

/// `record` preceded by its length, as the lane carries it.
pub fn framed(record: &[u8]) -> io::Result<Vec<u8>> {
    let len = u16::try_from(record.len()).map_err(|_| broken("record too large"))?;
    let mut bytes = Vec::with_capacity(record.len() + 2);
    bytes.extend_from_slice(&len.to_le_bytes());
    bytes.extend_from_slice(record);
    Ok(bytes)
}

#[cfg(test)]
mod tests;
