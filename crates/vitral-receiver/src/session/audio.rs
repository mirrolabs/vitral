// SPDX-License-Identifier: AGPL-3.0-only
//! The audio messages of a session (spec section 5.18): the stream handed
//! to the sound's thread as it arrives, never with a frame, and where the
//! sound is handed to the window, whose speaker button says it.

use std::sync::atomic::Ordering;

use vitral_proto::{audio_owner, Message};
use vitral_receiver_core::Event;
use vitral_transport::MessageWriter;

use super::{Session, ASKED_FOR_SOUND};
use crate::{Result, SoundChoice};

impl<W: MessageWriter> Session<'_, W> {
    /// Handles `AudioStart`, `AudioPacket` and `AudioOwner`.
    pub(super) fn on_audio(&mut self, event: Event) -> Result<()> {
        match event {
            Event::AudioStart {
                channels, frame_us, ..
            } => {
                if let Some(sound) = self.sound {
                    sound.begin(channels, frame_us);
                }
            }
            Event::AudioPacket {
                seq,
                captured_us,
                data,
            } => {
                if let Some(sound) = self.sound {
                    sound.packet(seq, captured_us, data);
                }
            }
            Event::AudioOwner { state, name } => self.on_owner(state, name)?,
            _ => {}
        }
        Ok(())
    }

    /// The sender says where the sound is.
    fn on_owner(&mut self, state: u8, name: String) -> Result<()> {
        let here = match state {
            audio_owner::HERE => "here",
            audio_owner::MUTED => "here, muted",
            audio_owner::OFF => "never here: the computer's user switched it off",
            _ if name.is_empty() => "on no device",
            _ => "on another device",
        };
        eprintln!("vitral-receiver: audio: the sound is {here}");
        // A stream that stops here ends: the sender sent its last packet.
        if state != audio_owner::HERE {
            if let Some(sound) = self.sound {
                sound.stop();
            }
        }
        // `--sound here` asks for it once, where it is not here already.
        let ask = self.args.sound == SoundChoice::Here
            && state == audio_owner::ELSEWHERE
            && !ASKED_FOR_SOUND.swap(true, Ordering::Relaxed);
        if ask {
            self.send(&Message::AudioWant { play: true })?;
        }
        let mut shared = self.shared()?;
        shared.sound = Some((state, name));
        shared.wake();
        Ok(())
    }
}
