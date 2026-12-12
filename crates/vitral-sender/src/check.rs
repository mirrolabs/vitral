// SPDX-License-Identifier: AGPL-3.0-only
//! What a receiver says it shows ([`Message::Check`]): the sum of its
//! picture after a frame, which the sender compares with what it records
//! once that frame holds the whole screen exactly
//! ([`crate::screen`]), and says in its log whether they are the same.
//!
//! [`Message::Check`]: vitral_proto::Message::Check

use vitral_proto::caps;

use crate::{ConnectedReceiver, Result};

/// The sum of a receiver's picture of `output` once frame `seq` was
/// applied ([`vitral_proto::picture_hash`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Check {
    pub output: u16,
    pub seq: u64,
    pub hash: u64,
}

impl ConnectedReceiver {
    /// Keeps what the receiver says it shows, the last said only.
    pub(crate) fn checked(&mut self, output: u16, seq: u64, hash: u64) -> Result<()> {
        if self.engine.negotiated().unwrap_or(0) & caps::CHECK == 0 {
            return Err("a check that was not negotiated".into());
        }
        self.check = Some(Check { output, seq, hash });
        Ok(())
    }

    /// What the receiver said it shows, if it said so since last asked,
    /// with whether it had every frame that carried pixels by then.
    pub fn take_check(&mut self) -> Option<(Check, bool)> {
        let check = self.check.take()?;
        Some((check, check.seq >= self.last_content))
    }
}
