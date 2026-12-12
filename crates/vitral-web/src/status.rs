// SPDX-License-Identifier: AGPL-3.0-only
//! The statuses the link side shows on the page's overlay, the first
//! argument of a `SHOW` message (`bridge.rs`).
//!
//! The page shows each in its language (`page/overlay.rs`) and decides from
//! it whether to link again ([`crate::recovery`]).

/// Hides the overlay.
pub const HIDE: &str = "";
/// The pairing code, in the message's detail.
pub const CODE: &str = "code";
/// The session failed; the reason is in the message's detail.
pub const FAILED: &str = "failed";
/// Greeted, the first picture not there yet.
pub const PREPARING: &str = "preparing";
/// The link closed after it showed the screen.
pub const DISCONNECTED: &str = "disconnected";
/// The link closed before it showed the screen.
pub const UNREACHED: &str = "unreached";
/// The computer stopped sharing its screen; the page links again.
pub const STOPPED: &str = "stopped";
/// Another device took the screen; the page waits for `TAKE_BACK`.
pub const REPLACED: &str = "replaced";
/// The link closed before the code shown was typed; the page waits for
/// `TAKE_BACK`, which shows a new code.
pub const UNPAIRED: &str = "unpaired";
/// The user disconnected; the page waits for `TAKE_BACK`.
pub const ENDED: &str = "ended";
/// The page found the computer offline or unreachable and closed the link.
pub const LOST: &str = "lost";

/// The detail of [`FAILED`] when the receiver core refuses a message from
/// the sender: the error's description, which the user reads.
pub fn refused(error: vitral_receiver_core::ReceiverError) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use vitral_receiver_core::ReceiverError;

    #[test]
    fn a_refused_message_is_described_in_words() {
        assert_eq!(
            refused(ReceiverError::NotVideoLayer(7)),
            "layer 7 is not a video layer"
        );
        assert_eq!(refused(ReceiverError::UnknownLayer(3)), "unknown layer 3");
    }
}
