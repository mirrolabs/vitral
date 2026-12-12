// SPDX-License-Identifier: AGPL-3.0-only
//! Bytes of the frame messages: the sender's commit, and the receiver's
//! acknowledgement and picture check.

use super::{ty, DecodeError, In, Out};
use crate::Message;

/// Writes `msg` if it belongs to this group; returns false otherwise.
pub(super) fn encode(o: &mut Out, msg: &Message) -> bool {
    match msg {
        Message::Commit {
            output,
            seq,
            sent_us,
        } => {
            o.u8(ty::COMMIT);
            o.u16(*output);
            o.u64(*seq);
            o.u64(*sent_us);
        }
        Message::Ack {
            output,
            seq,
            sent_us,
        } => {
            o.u8(ty::ACK);
            o.u16(*output);
            o.u64(*seq);
            o.u64(*sent_us);
        }
        Message::Check { output, seq, hash } => {
            o.u8(ty::CHECK);
            o.u16(*output);
            o.u64(*seq);
            o.u64(*hash);
        }
        _ => return false,
    }
    true
}

/// Reads a message of type `kind` after its type byte, if it belongs to
/// this group; `Ok(None)` otherwise.
pub(super) fn decode(kind: u8, i: &mut In<'_>) -> Result<Option<Message>, DecodeError> {
    Ok(Some(match kind {
        ty::COMMIT => Message::Commit {
            output: i.u16()?,
            seq: i.u64()?,
            sent_us: i.u64()?,
        },
        ty::ACK => Message::Ack {
            output: i.u16()?,
            seq: i.u64()?,
            sent_us: i.u64()?,
        },
        ty::CHECK => Message::Check {
            output: i.u16()?,
            seq: i.u64()?,
            hash: i.u64()?,
        },
        _ => return Ok(None),
    }))
}
