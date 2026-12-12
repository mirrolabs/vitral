// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of the audio messages of [`super::super`].

use super::super::*;
use crate::{AudioCodec, Message};

#[test]
fn audio_messages_are_checked() {
    let start = |codec: u8, channels: u8, frame_us: u32| {
        let mut b = vec![super::super::ty::AUDIO_START, codec, channels];
        b.extend_from_slice(&frame_us.to_le_bytes());
        decode(&b)
    };
    assert!(start(0, 2, 10_000).is_ok());
    assert!(start(0, 1, 60_000).is_ok(), "mono, the longest frame");
    assert!(start(1, 2, 10_000).is_err(), "an unknown codec");
    assert!(start(0, 0, 10_000).is_err(), "no channel");
    assert!(start(0, 3, 10_000).is_err(), "three channels");
    assert!(start(0, 2, 15_000).is_err(), "not an Opus frame duration");
    let packet = |len: usize| {
        encode(&Message::AudioPacket {
            seq: 7,
            captured_us: 0,
            data: vec![0x80; len],
        })
    };
    assert!(decode(&packet(1)).is_ok());
    assert!(decode(&packet(crate::MAX_AUDIO_PACKET)).is_ok());
    assert!(decode(&packet(0)).is_err(), "an empty packet");
    assert!(
        decode(&packet(crate::MAX_AUDIO_PACKET + 1)).is_err(),
        "longer than a packet may be"
    );
    // Longer than its length field: cut there, so the rest is refused.
    assert!(decode(&packet(70_000)).is_err());
}

#[test]
fn only_audio_skips_the_frames() {
    let audio = Message::AudioPacket {
        seq: 0,
        captured_us: 0,
        data: vec![0xfc],
    };
    assert!(audio.is_audio());
    assert!(!Message::LayerDestroy { layer: 1 }.is_audio());
    assert!(
        !Message::AudioWant { play: true }.is_audio(),
        "the receiver's"
    );
    assert!(
        decode(&[super::super::ty::AUDIO_WANT, 2]).is_err(),
        "not a boolean"
    );
    assert!(
        decode(&[super::super::ty::AUDIO_OWNER, 4, 0]).is_err(),
        "an unknown state"
    );
    let owner = |name: &str| {
        let mut b = vec![super::super::ty::AUDIO_OWNER, 0, name.len() as u8];
        b.extend_from_slice(name.as_bytes());
        decode(&b)
    };
    assert!(owner("").is_ok(), "none");
    assert!(owner("a\nb").is_err(), "a control character");
    assert!(owner(&"x".repeat(crate::MAX_AUDIO_NAME + 1)).is_err());
    let long = Message::AudioOwner {
        state: crate::audio_owner::HERE,
        name: "é".repeat(40),
    };
    assert!(decode(&encode(&long)).is_ok(), "cut at a character");
    assert_eq!(AudioCodec::Opus.cap(), crate::caps::AUDIO_OPUS);
    assert_eq!(crate::caps::names(crate::caps::AUDIO_OPUS), ["opus"]);
}

#[test]
fn a_start_carries_the_key_of_the_audio_lane_or_none() {
    let mut b = vec![super::super::ty::AUDIO_START, 0, 2];
    b.extend_from_slice(&10_000u32.to_le_bytes());
    let Ok(Message::AudioStart { key: None, .. }) = decode(&b) else {
        panic!("a start without a key");
    };
    let mut keyed = b.clone();
    keyed.extend(0..32u8);
    let Ok(Message::AudioStart { key: Some(key), .. }) = decode(&keyed) else {
        panic!("a start with a key");
    };
    assert_eq!(key[31], 31);
    assert_eq!(encode(&decode(&keyed).unwrap()), keyed);
    // A key is 32 bytes, neither less nor more.
    for len in [1, 16, 31] {
        let mut short = b.clone();
        short.extend(std::iter::repeat_n(1, len));
        assert!(decode(&short).is_err(), "{len} bytes of key");
    }
    keyed.push(0);
    assert_eq!(decode(&keyed), Err(DecodeError::TrailingBytes(1)));
}

#[test]
fn the_audio_lane_is_a_feature_of_its_own() {
    use crate::caps;
    assert_eq!(caps::AUDIO_LANE, 1 << 24);
    assert_ne!(caps::ALL & caps::AUDIO_LANE, 0);
    assert_eq!(caps::names(caps::AUDIO_LANE), ["audio-lane"]);
    let lane = caps::AUDIO_OPUS | caps::AUDIO_LANE;
    assert_eq!(caps::negotiate(lane, lane), lane);
    assert_eq!(caps::negotiate(lane, caps::AUDIO_OPUS), caps::AUDIO_OPUS);
    assert_eq!(caps::negotiate(caps::AUDIO_OPUS, lane), caps::AUDIO_OPUS);
}
