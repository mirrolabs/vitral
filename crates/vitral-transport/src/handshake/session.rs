// SPDX-License-Identifier: AGPL-3.0-only
//! The records of an established link: Vitral messages sealed into them,
//! and opened and reassembled from them (spec section 3.1, step 6).

use std::io;
use std::sync::Arc;

use snow::StatelessTransportState;
use vitral_proto::{decode, encode, Message, MAX_FRAME_LEN};

use super::{crypto, MAX_PLAIN, MAX_RECORD, TAG};
use crate::invalid;

/// Upper bound on decrypted bytes buffered in [`Opener`] while reassembling a
/// single Vitral frame: header + largest valid frame + one trailing record.
const MAX_REASSEMBLY_BUF: usize = 4 + MAX_FRAME_LEN + MAX_PLAIN;

/// Advances a Noise transport nonce, refusing `u64::MAX` (Noise §11.1).
fn next_nonce(nonce: u64) -> io::Result<u64> {
    nonce
        .checked_add(1)
        .filter(|&n| n < u64::MAX)
        .ok_or_else(|| crypto("nonce exhausted"))
}

/// Seals Vitral messages into records.
pub struct Sealer {
    pub(super) transport: Arc<StatelessTransportState>,
    pub(super) nonce: u64,
}

impl Sealer {
    /// The records that carry `msg`: its frame (length and payload), cut into
    /// pieces that fit in a record.
    pub fn seal(&mut self, msg: &Message) -> io::Result<Vec<Vec<u8>>> {
        let payload = encode(msg);
        if payload.is_empty() || payload.len() > MAX_FRAME_LEN {
            return Err(crypto("message too large"));
        }
        let mut frame = Vec::with_capacity(payload.len() + 4);
        frame.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        frame.extend_from_slice(&payload);
        let mut records = Vec::with_capacity(frame.len() / MAX_PLAIN + 1);
        for chunk in frame.chunks(MAX_PLAIN) {
            let next = next_nonce(self.nonce)?;
            let mut out = vec![0u8; chunk.len() + TAG];
            let n = self
                .transport
                .write_message(self.nonce, chunk, &mut out)
                .map_err(crypto)?;
            self.nonce = next;
            out.truncate(n);
            records.push(out);
        }
        Ok(records)
    }
}

/// Opens records and reassembles the Vitral messages they carry.
pub struct Opener {
    pub(super) transport: Arc<StatelessTransportState>,
    pub(super) nonce: u64,
    pub(super) buf: Vec<u8>,
}

impl Opener {
    /// Decrypts one record. Call [`Opener::next_message`] afterwards until it
    /// returns `None`.
    pub fn push(&mut self, record: &[u8]) -> io::Result<()> {
        if record.len() > MAX_RECORD {
            return Err(crypto("record too large"));
        }
        let next = next_nonce(self.nonce)?;
        let mut out = vec![0u8; record.len()];
        let n = self
            .transport
            .read_message(self.nonce, record, &mut out)
            .map_err(crypto)?;
        if self.buf.len().saturating_add(n) > MAX_REASSEMBLY_BUF {
            return Err(crypto("reassembly buffer exceeded"));
        }
        self.nonce = next;
        self.buf.extend_from_slice(&out[..n]);
        Ok(())
    }

    /// The next complete message, if the records so far hold one.
    pub fn next_message(&mut self) -> io::Result<Option<Message>> {
        if self.buf.len() < 4 {
            return Ok(None);
        }
        let len = u32::from_le_bytes([self.buf[0], self.buf[1], self.buf[2], self.buf[3]]) as usize;
        if len == 0 || len > MAX_FRAME_LEN {
            return Err(crypto("frame length out of range"));
        }
        if self.buf.len() < 4 + len {
            return Ok(None);
        }
        let msg = decode(&self.buf[4..4 + len]).map_err(invalid)?;
        self.buf.drain(..4 + len);
        Ok(Some(msg))
    }

    /// True if part of a message is waiting for more records.
    pub fn is_mid_message(&self) -> bool {
        !self.buf.is_empty()
    }
}

/// An established link's encryption, in both directions.
pub struct Session {
    pub sealer: Sealer,
    pub opener: Opener,
}
