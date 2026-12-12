// SPDX-License-Identifier: AGPL-3.0-only
//! The second word of features (`caps::more`, spec §4.2.1).
//!
//! A peer that has features of the second word sets `caps::MORE` in its
//! greeting. Once both greetings announced it, each peer sends `Features`
//! right after accepting the other's greeting.

use vitral_proto::{caps, Message};

use crate::{require, Applied, Event, Receiver, ReceiverError};

/// The second word of features: what this receiver announces, and what
/// both peers announced once the sender's `Features` arrived.
#[derive(Debug, Default)]
pub(crate) struct SecondCaps {
    own: u32,
    negotiated: Option<u32>,
}

impl Receiver {
    /// The same receiver, also announcing the features of the second word
    /// in `caps`. Its greeting sets `caps::MORE` when there are any.
    pub fn with_more_caps(mut self, caps: u32) -> Self {
        self.more_caps.own = caps & caps::more::ALL;
        match self.more_caps.own {
            0 => self.caps &= !caps::MORE,
            _ => self.caps |= caps::MORE,
        }
        self
    }

    /// The `Features` message to send right after the sender's greeting, or
    /// `None` unless both greetings announced `caps::MORE`.
    pub fn features(&self) -> Option<Message> {
        (self.negotiated? & caps::MORE != 0).then_some(Message::Features {
            caps: self.more_caps.own,
        })
    }

    /// The features of the second word the link may use; 0 until the
    /// sender's `Features` arrived.
    pub fn negotiated_more(&self) -> u32 {
        self.more_caps.negotiated.unwrap_or(0)
    }

    /// Applies the sender's `Features`: allowed once, after both greetings
    /// announced `caps::MORE`.
    pub(crate) fn features_from(&mut self, offered: u32, negotiated: u32) -> Applied {
        require(negotiated, caps::MORE, "more")?;
        if self.more_caps.negotiated.is_some() {
            return Err(ReceiverError::UnexpectedMessage("second features"));
        }
        let negotiated = caps::more::negotiate(self.more_caps.own, offered);
        self.more_caps.negotiated = Some(negotiated);
        Ok(Some(Event::Features { caps: negotiated }))
    }
}

#[cfg(test)]
mod tests {
    use vitral_proto::{caps, Message, Role, VERSION};

    use crate::{Limits, Receiver};

    fn sender_hello(caps: u32) -> Message {
        Message::Hello {
            version: VERSION,
            role: Role::Sender,
            caps,
        }
    }

    #[test]
    fn the_second_word_is_announced_and_negotiated_after_the_greeting() {
        let plain = Receiver::with_caps(Limits::default(), caps::ALL);
        let Message::Hello {
            caps: announced, ..
        } = plain.hello()
        else {
            panic!("a hello");
        };
        assert_eq!(announced & caps::MORE, 0, "nothing more to announce");
        let mut r = plain.with_more_caps(caps::more::WINDOWS);
        let Message::Hello {
            caps: announced, ..
        } = r.hello()
        else {
            panic!("a hello");
        };
        assert_ne!(announced & caps::MORE, 0);
        assert_eq!(r.features(), None, "before the sender's greeting");
        r.handle(sender_hello(caps::ALL)).unwrap();
        assert_eq!(
            r.features(),
            Some(Message::Features {
                caps: caps::more::WINDOWS
            })
        );
        assert_eq!(r.negotiated_more(), 0, "until the sender's features");
        assert_eq!(
            r.handle(Message::Features { caps: u32::MAX }),
            Ok(Some(crate::Event::Features {
                caps: caps::more::WINDOWS
            }))
        );
        assert_eq!(r.negotiated_more(), caps::more::WINDOWS);
        assert!(r.handle(Message::Features { caps: 1 }).is_err(), "twice");
    }

    #[test]
    fn features_without_more_are_a_protocol_error() {
        let mut r = Receiver::with_caps(Limits::default(), caps::ALL).with_more_caps(1);
        r.handle(sender_hello(caps::ALL & !caps::MORE)).unwrap();
        assert_eq!(r.features(), None);
        assert!(r.handle(Message::Features { caps: 1 }).is_err());
    }
}
