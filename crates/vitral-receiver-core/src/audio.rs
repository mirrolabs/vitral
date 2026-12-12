// SPDX-License-Identifier: AGPL-3.0-only
//! The sender's audio stream (spec §5.18): checked, then handed to the
//! application, which decodes and plays it.
//!
//! Audio is never part of a frame: these messages do not wait for a commit
//! and change nothing in the layers.

use vitral_proto::{caps, AudioCodec};

use crate::{require, Applied, Event, Receiver, ReceiverError};

impl Receiver {
    /// Starts or restarts the audio stream; with a `key`, its packets come
    /// on the audio lane.
    pub(crate) fn audio_start(
        &mut self,
        codec: AudioCodec,
        channels: u8,
        frame_us: u32,
        key: Option<[u8; 32]>,
        negotiated: u32,
    ) -> Applied {
        require(negotiated, codec.cap(), "audio codec")?;
        if key.is_some() {
            require(negotiated, caps::AUDIO_LANE, "audio lane")?;
        }
        self.audio_started = true;
        Ok(Some(Event::AudioStart {
            codec,
            channels,
            frame_us,
            key,
        }))
    }

    /// Hands one packet of the started stream to the application to play.
    pub(crate) fn audio_packet(
        &mut self,
        seq: u32,
        captured_us: u64,
        data: Vec<u8>,
        negotiated: u32,
    ) -> Applied {
        require(negotiated, caps::AUDIO_OPUS, "audio codec")?;
        if !self.audio_started {
            return Err(ReceiverError::AudioNotStarted);
        }
        Ok(Some(Event::AudioPacket {
            seq,
            captured_us,
            data,
        }))
    }
}

#[cfg(test)]
mod tests {
    use vitral_proto::{Message, Role, VERSION};

    use super::*;

    fn connected(sender_caps: u32) -> Receiver {
        let mut r = Receiver::with_caps(Default::default(), caps::ALL);
        r.handle(Message::Hello {
            version: VERSION,
            role: Role::Sender,
            caps: sender_caps,
        })
        .unwrap();
        r
    }

    fn start() -> Message {
        Message::AudioStart {
            codec: AudioCodec::Opus,
            channels: 2,
            frame_us: 10_000,
            key: None,
        }
    }

    fn packet(seq: u32) -> Message {
        Message::AudioPacket {
            seq,
            captured_us: u64::from(seq) * 10_000,
            data: vec![0xfc, 1, 2],
        }
    }

    #[test]
    fn a_stream_started_hands_its_packets_over() {
        let mut r = connected(caps::ALL);
        assert_eq!(
            r.handle(start()).unwrap(),
            Some(Event::AudioStart {
                codec: AudioCodec::Opus,
                channels: 2,
                frame_us: 10_000,
                key: None,
            })
        );
        let Some(Event::AudioPacket { seq, data, .. }) = r.handle(packet(4)).unwrap() else {
            panic!("no packet handed over");
        };
        assert_eq!((seq, data), (4, vec![0xfc, 1, 2]));
    }

    #[test]
    fn audio_not_negotiated_or_not_started_is_refused() {
        let mut r = connected(caps::ALL & !caps::AUDIO_OPUS);
        assert_eq!(
            r.handle(start()),
            Err(ReceiverError::NotNegotiated("audio codec"))
        );
        assert!(r.handle(packet(0)).is_err());
        let mut r = connected(caps::ALL);
        assert_eq!(r.handle(packet(0)), Err(ReceiverError::AudioNotStarted));
    }

    #[test]
    fn a_key_for_the_audio_lane_needs_the_lane_negotiated() {
        let keyed = Message::AudioStart {
            codec: AudioCodec::Opus,
            channels: 2,
            frame_us: 10_000,
            key: Some([9; 32]),
        };
        let mut r = connected(caps::ALL & !caps::AUDIO_LANE);
        assert_eq!(
            r.handle(keyed.clone()),
            Err(ReceiverError::NotNegotiated("audio lane"))
        );
        let mut r = connected(caps::ALL);
        let Ok(Some(Event::AudioStart { key, .. })) = r.handle(keyed) else {
            panic!("the start was not handed over");
        };
        assert_eq!(key, Some([9; 32]));
        // The packets the lane carries are handed over as those of the link.
        assert!(matches!(
            r.handle(packet(1)),
            Ok(Some(Event::AudioPacket { seq: 1, .. }))
        ));
    }

    #[test]
    fn where_the_sound_plays_is_handed_over() {
        let mut r = connected(caps::ALL);
        let owner = Message::AudioOwner {
            state: vitral_proto::audio_owner::ELSEWHERE,
            name: "Pixel · Chrome".into(),
        };
        assert_eq!(
            r.handle(owner.clone()).unwrap(),
            Some(Event::AudioOwner {
                state: 0,
                name: "Pixel · Chrome".into()
            })
        );
        let mut r = connected(caps::ALL & !caps::AUDIO_OPUS);
        assert!(r.handle(owner).is_err());
    }

    #[test]
    fn a_receiver_announces_audio_only_when_asked() {
        let Message::Hello { caps: offered, .. } = Receiver::default().hello() else {
            panic!("not a hello");
        };
        assert_eq!(offered & (caps::AUDIO_OPUS | caps::AUDIO_LANE), 0);
    }
}
