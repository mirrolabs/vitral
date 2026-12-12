// SPDX-License-Identifier: AGPL-3.0-only
//! The text cursor (`Caret`), for an application that keeps the area where
//! the user types in view.

use vitral_proto::{caps, Message};

use crate::{require, Applied, Event, Receiver, ReceiverError};

impl Receiver {
    /// Applies a `Caret`: the text cursor's area on a known output, or that
    /// there is none.
    pub(crate) fn caret(&mut self, msg: Message, negotiated: u32) -> Applied {
        let Message::Caret {
            output,
            x,
            y,
            width,
            height,
        } = msg
        else {
            return Err(ReceiverError::UnexpectedMessage(msg.kind()));
        };
        require(negotiated, caps::CARET, "caret")?;
        if !self.outputs.contains_key(&output) {
            return Err(ReceiverError::UnknownOutput(output));
        }
        let area = (width > 0 && height > 0).then_some((x, y, width, height));
        Ok(Some(Event::Caret { output, area }))
    }
}
