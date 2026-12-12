// SPDX-License-Identifier: AGPL-3.0-only
//! The sound this computer plays, sent to the device its user chose
//! (`--audio`, `docs/audio.md`): recorded and coded by `vitral-audio`, and
//! written to the receiver's link by a thread of its own, between the
//! messages of any frame and never held back by flow control ([`Writer`]);
//! on a WebTransport link, its packets on a lane of their own, never behind
//! the pictures (`lane`).

use std::sync::Arc;

#[cfg(feature = "audio")]
use std::io;
#[cfg(feature = "audio")]
use vitral_proto::Message;

/// The sending half of a link, which the sound shares with the frames
/// ([`crate::LinkWriter`]).
pub use crate::link_writer::LinkWriter as Writer;

pub(crate) mod lane;

/// What the log says after `audio: device DEVICE` when the application
/// asks for the sound on a device none of whose links takes it.
pub const NO_SOUND: &str = "has no link that takes sound";

/// Whether the sender sends its sound (`--audio`).
#[derive(clap::ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioSwitch {
    /// Send it, where it can be recorded.
    On,
    /// Never send it.
    Off,
}

#[cfg(feature = "audio")]
mod hub {
    use super::*;

    pub use vitral_audio::Hub;

    impl vitral_audio::Sink for Writer {
        fn send(&mut self, msg: &Message) -> io::Result<()> {
            self.send_audio(msg)
        }
    }

    /// Starts recording the computer's sound, if `switch` says so and it
    /// can be; says in the log what was found.
    pub fn start(program: &'static str, switch: AudioSwitch) -> Option<Arc<Hub>> {
        if switch == AudioSwitch::Off {
            say!(program, "audio: off (--audio off)");
            return None;
        }
        match Hub::start(program, vitral_audio::Source::System) {
            Ok(hub) => Some(hub),
            Err(e) => {
                say!(program, "audio: none: {e}");
                None
            }
        }
    }

    /// Switches the sound of `device` on or off (`sound DEVICE on|off`).
    pub fn switch(device: &str, on: bool) {
        vitral_audio::switch(device, on);
    }
}

#[cfg(not(feature = "audio"))]
mod hub {
    use super::*;

    /// No audio in this build.
    pub enum Hub {}

    impl Hub {
        pub fn join(&self, _: &str, _: &str, _: Box<Writer>) -> u64 {
            match *self {}
        }
        pub fn want(&self, _: u64, _: bool) {
            match *self {}
        }
        pub fn want_device(&self, _: &str) -> bool {
            match *self {}
        }
        pub fn leave(&self, _: u64) {
            match *self {}
        }
    }

    pub fn start(program: &'static str, switch: AudioSwitch) -> Option<Arc<Hub>> {
        if switch == AudioSwitch::On {
            say!(program, "audio: none: this build sends no sound");
        }
        None
    }

    pub fn switch(_: &str, _: bool) {}
}

pub use hub::{start, switch, Hub};
