// SPDX-License-Identifier: AGPL-3.0-only
//! Links that carry Vitral messages between a sender and a receiver.
//!
//! A link has two halves, a [`MessageWriter`] and a [`MessageReader`]. Each
//! half works on its own thread, so a sender can push frames while it reads
//! acknowledgements. Links carry [`vitral_proto::Message`] values; the
//! messages themselves come from `vitral-engine` and go to
//! `vitral-receiver-core`.
//!
//! Available links:
//!
//! - [`secure`]: TCP, encrypted and authenticated, with pairing (spec §3.1).
//!   The applications use it for every connection. [`handshake`] is its
//!   handshake and pairing without I/O, so that a browser runs the same code.
//!   [`identity`] holds the keys and the list of paired devices.
//! - [`web`]: the secure link over WebSocket for browsers (spec §3.2), and the
//!   server of the receiver page. Over WebTransport, the audio lane ([`lane`])
//!   and the cursor datagram lane ([`cursor_lane`]) run beside it.
//! - [`tcp`]: plain TCP, unencrypted, for tests on the loopback interface only.
//!   The specification forbids it on a network.
//! - [`memory`]: an in-process channel, for benchmarks, tests and examples.
//!
//! Over a USB cable, a phone sharing its connection or a board set up as a USB
//! Ethernet gadget is a network interface of this computer, and the links
//! above run over it unchanged. [`usb`] tells which addresses are on such an
//! interface, so that senders list them first (`docs/usb.md`).

use std::io;

use vitral_proto::Message;

pub mod audio_lane;
pub mod base64;
pub mod cursor_lane;
pub mod handshake;
pub mod identity;
pub mod kem;
pub mod log_lines;
pub mod memory;
mod queued;
mod random;
pub mod secure;
pub mod stdin;
pub mod tcp;
#[cfg(test)]
pub(crate) mod testing;
#[cfg(not(target_arch = "wasm32"))]
pub mod usb;
pub mod web;

pub use base64::base64url;
pub use random::{new_lane_key, LANE_KEY_LEN};

/// The audio lane under its earlier names: [`audio_lane`] is the module, and
/// its types are named after it.
pub mod lane {
    pub use crate::audio_lane::{
        framed, AudioLaneLink as LaneLink, AudioOpener as Opener, AudioSealer as Sealer, Records,
        KEY_LEN, MAX_RECORD, PREAMBLE,
    };
    pub use crate::new_lane_key as new_key;
}

/// The sending half of a link.
pub trait MessageWriter: Send {
    /// Queues one message. Returns the bytes it adds to the wire.
    fn send(&mut self, msg: &Message) -> io::Result<usize>;
    /// Pushes queued bytes out. Called after each commit.
    fn flush(&mut self) -> io::Result<()>;
    /// Flushes and tells the peer that no more messages will follow.
    /// The peer's reader then returns `Ok(None)`.
    fn close(&mut self) -> io::Result<()>;
}

/// The receiving half of a link.
pub trait MessageReader: Send {
    /// Waits for the next message. `Ok(None)` means the peer closed the link.
    fn recv(&mut self) -> io::Result<Option<Message>>;
}

/// Converts a protocol decode error into an I/O error.
pub(crate) fn invalid(e: vitral_proto::DecodeError) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}
