// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of the chroma of video layers: 4:4:4 only where both peers offer
//! it for the codec the link takes.

use vitral_proto::{caps, Chroma, Codec, Message, Role, VERSION};

use crate::{Engine, EngineConfig, EngineError};

/// An engine whose sender encodes `sender`, linked to a receiver that
/// decodes `receiver`, with one output.
fn linked(sender: u32, receiver: u32) -> Engine {
    let mut e = Engine::new(EngineConfig {
        video: sender,
        ..EngineConfig::default()
    });
    e.accept_hello(&Message::Hello {
        version: VERSION,
        role: Role::Receiver,
        caps: receiver,
    })
    .unwrap();
    e.add_output(0, 640, 360, 60_000).unwrap();
    e
}

const HEVC_444: u32 = caps::VIDEO_HEVC | caps::VIDEO_HEVC_444;
const AV1_444: u32 = caps::VIDEO_AV1 | caps::VIDEO_AV1_444;

#[test]
fn yuv444_only_when_both_sides_have_it() {
    assert_eq!(linked(HEVC_444, HEVC_444).video_chroma(), Chroma::Yuv444);
    assert_eq!(linked(AV1_444, AV1_444).video_chroma(), Chroma::Yuv444);
    // The receiver decodes HEVC 4:4:4 only in software, so did not offer it;
    // or the sender's encoder takes no 4:4:4.
    let receiver_420 = linked(HEVC_444, caps::VIDEO_HEVC);
    assert_eq!(receiver_420.video_codec(), Some(Codec::Hevc));
    assert_eq!(receiver_420.video_chroma(), Chroma::Yuv420);
    assert_eq!(
        linked(caps::VIDEO_HEVC, HEVC_444).video_chroma(),
        Chroma::Yuv420
    );
    // No codec, no chroma to speak of.
    assert_eq!(linked(0, HEVC_444).video_chroma(), Chroma::Yuv420);
}

#[test]
fn yuv444_never_takes_the_link_to_another_codec() {
    // AV1 in 4:2:0 on both sides, HEVC in 4:4:4 on both: AV1 is taken, in
    // 4:2:0, as without the 4:4:4 bits.
    let both = caps::VIDEO_AV1 | HEVC_444;
    let e = linked(both, both);
    assert_eq!(e.video_codec(), Some(Codec::Av1));
    assert_eq!(e.video_chroma(), Chroma::Yuv420);
    // A codec given up falls to the next, which keeps its own 4:4:4.
    let mut e = linked(both, both);
    e.avoid_codec(Codec::Av1);
    assert_eq!(e.video_codec(), Some(Codec::Hevc));
    assert_eq!(e.video_chroma(), Chroma::Yuv444);
}

#[test]
fn an_encoder_that_refused_yuv444_leaves_it_for_the_link() {
    let mut e = linked(HEVC_444, HEVC_444);
    e.avoid_444(Codec::Hevc);
    assert_eq!(e.video_codec(), Some(Codec::Hevc));
    assert_eq!(e.video_chroma(), Chroma::Yuv420);
    assert_eq!(
        e.create_video_layer_in(5, 0, 64, 32, Chroma::Yuv444),
        Err(EngineError::NotNegotiated("4:4:4 video"))
    );
}

#[test]
fn the_layer_says_its_chroma() {
    let created = |e: &mut Engine, chroma| {
        e.create_video_layer_in(5, 0, 64, 32, chroma).unwrap();
        let msgs = e.commit(0, 0).unwrap();
        e.destroy_layer(5).unwrap();
        msgs.into_iter().find_map(|m| match m {
            Message::VideoCreate { chroma, .. } => Some(chroma),
            _ => None,
        })
    };
    let mut e = linked(HEVC_444, HEVC_444);
    assert_eq!(created(&mut e, Chroma::Yuv444), Some(Chroma::Yuv444));
    // An encoder that fell back to 4:2:0 makes a 4:2:0 layer, though 4:4:4
    // was negotiated.
    assert_eq!(created(&mut e, Chroma::Yuv420), Some(Chroma::Yuv420));
    // Not negotiated: refused, and the plain call is always 4:2:0.
    let mut plain = linked(caps::VIDEO_HEVC, HEVC_444);
    assert_eq!(
        plain.create_video_layer_in(5, 0, 64, 32, Chroma::Yuv444),
        Err(EngineError::NotNegotiated("4:4:4 video"))
    );
    assert_eq!(plain.create_video_layer(5, 0, 64, 32), Ok(Codec::Hevc));
}

#[test]
fn video_scale_requires_negotiation_valid_bounds_and_keyframe() {
    let caps = caps::VIDEO_H264 | caps::VIDEO_SCALE;
    let mut e = linked(caps, caps);
    assert!(e.scales_video());
    e.create_video_layer(5, 0, 1280, 720).unwrap();
    e.video_frame(5, true, vec![1, 2, 3]).unwrap();
    // Invalid sizes (odd, zero, or larger than display size) are rejected.
    assert_eq!(e.video_scale(5, 833, 468), Err(EngineError::InvalidSize));
    assert_eq!(e.video_scale(5, 1282, 720), Err(EngineError::InvalidSize));
    assert_eq!(e.video_scale(5, 0, 468), Err(EngineError::InvalidSize));
    // Valid downscale queues VideoScale and forces the next frame to be a keyframe.
    e.video_scale(5, 832, 464).unwrap();
    assert_eq!(
        e.video_frame(5, false, vec![4, 5]),
        Err(EngineError::KeyframeRequired(5))
    );
    e.video_frame(5, true, vec![6, 7]).unwrap();
    let msgs = e.commit(0, 0).unwrap();
    assert!(msgs.contains(&Message::VideoScale {
        layer: 5,
        width: 832,
        height: 464,
    }));
    // Without capability negotiation, scaling is refused.
    let mut no_scale = linked(caps, caps::VIDEO_H264);
    assert!(!no_scale.scales_video());
    no_scale.create_video_layer(5, 0, 1280, 720).unwrap();
    assert_eq!(
        no_scale.video_scale(5, 832, 464),
        Err(EngineError::NotNegotiated("video-scale"))
    );
}
