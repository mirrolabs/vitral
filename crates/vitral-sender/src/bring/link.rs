// SPDX-License-Identifier: AGPL-3.0-only
//! The window list on a receiver's link: whether it takes it, and its
//! messages, which go at once, part of no frame.

use vitral_proto::{caps, Message};
use vitral_transport::MessageWriter;

use crate::{ConnectedReceiver, Result};

impl ConnectedReceiver {
    /// True if the receiver takes the window list (`caps::more::WINDOWS`),
    /// once its `Features` came.
    pub fn takes_windows(&self) -> bool {
        self.engine.negotiated_more() & caps::more::WINDOWS != 0
    }

    /// True if the receiver understands `screen_flags::INTEGER_SCALE`.
    pub fn takes_integer_scale(&self) -> bool {
        self.engine.negotiated_more() & caps::more::INTEGER_SCALE != 0
    }

    /// True if the receiver was told that the list comes once the user
    /// logs in again (`caps::more::WINDOWS_AFTER_LOGIN`), and may ask for
    /// it meanwhile.
    pub fn awaits_windows(&self) -> bool {
        let more = self.engine.negotiated_more();
        more & caps::more::WINDOWS == 0 && more & caps::more::WINDOWS_AFTER_LOGIN != 0
    }

    /// Sends the window list's messages at once, if the receiver takes them.
    pub fn tell_windows(&mut self, msgs: &[Message]) -> Result<()> {
        if msgs.is_empty() || !self.takes_windows() {
            return Ok(());
        }
        for msg in msgs.iter().filter(|m| m.is_windows()) {
            self.stats.bytes += self.writer.send(msg)?;
        }
        self.writer.flush()?;
        Ok(())
    }
}
