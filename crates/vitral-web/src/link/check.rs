// SPDX-License-Identifier: AGPL-3.0-only
//! The page saying what it shows, when a check is due ([`crate::check`]).

use vitral_proto::Message;

use super::Connection;
use crate::bridge;

impl Connection {
    /// Sends the sum of the picture of `output` after frame `seq`, if a
    /// check is due and the page shows that picture as it is: no video
    /// shown over it, nothing waiting to be applied. A video layer drawn
    /// straight stays known while it rests hidden, for when it shows again;
    /// hidden, it shows nothing.
    pub(super) fn check(&mut self, output: u16, seq: u64) {
        if self.video_shown() || self.waiting.is_some() || !self.backlog.is_empty() {
            return;
        }
        if !self.health.checks.due(bridge::now()) {
            return;
        }
        if let Some(hash) = self.receiver.picture_hash(output) {
            self.send(&[Message::Check { output, seq, hash }]);
        }
    }

    /// Whether a video drawn straight shows over the picture.
    fn video_shown(&self) -> bool {
        self.direct
            .keys()
            .any(|&layer| !self.receiver.video_hidden(layer))
    }
}
