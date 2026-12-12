// SPDX-License-Identifier: AGPL-3.0-only
//! Where a link's sound goes: on its audio lane, where it has one and
//! `AUDIO_LANE` was negotiated (`vitral_transport::lane`, specification
//! section 5.18.1), or on the link itself.
//!
//! Each `AudioStart` opens the lane if it is not open yet and carries a
//! new key; the packets that follow go on the lane, sealed under it. A lane
//! that does not open, or that fails, is let go: the stream starts again on
//! the link, with an `AudioStart` without a key, and stays there.

use std::io;

use vitral_proto::{caps, Message};
use vitral_transport::audio_lane::{AudioLaneLink, AudioSealer, KEY_LEN};

/// The audio lane of a link, if it has one.
#[derive(Default)]
pub(crate) struct Lane {
    program: String,
    link: Option<Box<dyn AudioLaneLink>>,
    /// The stream sent on the lane now, if one is.
    sealer: Option<AudioSealer>,
    /// Starts with a key sent on this link.
    starts: u32,
    /// The last start, without a key, to start again on the link.
    last_start: Option<Message>,
    /// Whether the log said the lane opened.
    said: bool,
}

impl Lane {
    /// The lane `link` of a link, used if `negotiated` has it; `program`
    /// names the sender in the log.
    pub(crate) fn new(
        program: &str,
        link: Option<Box<dyn AudioLaneLink>>,
        negotiated: u32,
    ) -> Self {
        let both = caps::AUDIO_OPUS | caps::AUDIO_LANE;
        Self {
            program: program.to_owned(),
            link: link.filter(|_| negotiated & both == both),
            ..Self::default()
        }
    }

    /// Sends `msg`, a message of the sound: an `AudioPacket` on the lane if
    /// its stream goes there, anything else through `main`, the link.
    pub(crate) fn route(
        &mut self,
        msg: &Message,
        main: &mut dyn FnMut(&Message) -> io::Result<()>,
    ) -> io::Result<()> {
        match *msg {
            Message::AudioStart {
                codec,
                channels,
                frame_us,
                ..
            } => {
                let start = |key| Message::AudioStart {
                    codec,
                    channels,
                    frame_us,
                    key,
                };
                self.sealer = None;
                self.last_start = Some(start(None));
                let Some(key) = self.open() else {
                    return main(&start(None));
                };
                main(&start(Some(key)))?;
                self.sealer = Some(AudioSealer::new(self.starts, &key));
                self.starts = self.starts.wrapping_add(1);
                Ok(())
            }
            Message::AudioPacket { .. } => {
                let (Some(sealer), Some(link)) = (&mut self.sealer, &mut self.link) else {
                    return main(msg);
                };
                // A lane whose network takes nothing for now: the packet
                // is dropped, before its seal numbers it, as one lost.
                if link.full() {
                    return Ok(());
                }
                let sent = sealer.seal(msg).and_then(|r| link.write_record(&r));
                let Err(e) = sent else {
                    return Ok(());
                };
                self.let_go(&e);
                if let Some(start) = &self.last_start {
                    main(start)?;
                }
                main(msg)
            }
            _ => main(msg),
        }
    }

    /// Opens the lane if needed, and makes a key for a new stream on it;
    /// `None` if there is no lane.
    fn open(&mut self) -> Option<[u8; KEY_LEN]> {
        let link = self.link.as_mut()?;
        match link.open().and_then(|()| vitral_transport::new_lane_key()) {
            Ok(key) => {
                if !std::mem::replace(&mut self.said, true) {
                    eprintln!(
                        "{}: audio: the sound goes on a lane of its own",
                        self.program
                    );
                }
                Some(key)
            }
            Err(e) => {
                self.let_go(&e);
                None
            }
        }
    }

    /// The lane failed: the sound goes on the link from now on.
    fn let_go(&mut self, why: &io::Error) {
        eprintln!(
            "{}: audio: the audio lane failed ({why}); the sound goes on the link",
            self.program
        );
        self.link = None;
        self.sealer = None;
    }
}

#[cfg(test)]
mod tests;
