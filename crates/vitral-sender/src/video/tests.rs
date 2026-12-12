// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super::ReceiverVideo`].

use vitral_engine::EngineConfig;
use vitral_proto::{Codec, Message, Role, VERSION};

use super::*;

#[test]
fn a_receiver_whose_every_codec_failed_to_start_has_no_video() {
    let mut engine = Engine::new(EngineConfig {
        video: caps::VIDEO_HEVC | caps::VIDEO_H264,
        ..EngineConfig::default()
    });
    engine
        .accept_hello(&Message::Hello {
            version: VERSION,
            role: Role::Receiver,
            caps: caps::ALL,
        })
        .unwrap();
    let video = ReceiverVideo::new(VideoPlace {
        layer: 2,
        z: 1,
        program: "test",
    });
    let settings = VideoSettings {
        acceleration: Some(Acceleration::HardwareOnly),
        fps: 60,
        steady: false,
    };
    assert!(video.can_play(&engine, settings));
    // `--video off`.
    let off = VideoSettings {
        acceleration: None,
        ..settings
    };
    assert!(!video.can_play(&engine, off));
    // HEVC's encoder would not start: H.264 is left.
    engine.avoid_codec(Codec::Hevc);
    assert!(video.can_play(&engine, settings));
    // Nor would H.264's: no video, and what moves goes in whole frames.
    engine.avoid_codec(Codec::H264);
    assert!(!video.can_play(&engine, settings));
}

#[test]
fn a_new_encoder_of_the_same_size_keeps_the_layer_shown() {
    let codec = Codec::Hevc;
    if !Encoder::available(codec, Acceleration::AllowSoftware) {
        eprintln!("no HEVC encoder here; skipped");
        return;
    }
    let mut engine = Engine::new(EngineConfig {
        video: caps::VIDEO_HEVC,
        ..EngineConfig::default()
    });
    engine
        .accept_hello(&Message::Hello {
            version: VERSION,
            role: Role::Receiver,
            caps: caps::ALL,
        })
        .unwrap();
    engine.add_output(0, 128, 128, 60_000).unwrap();
    let encoder = || {
        let config =
            vitral_video::EncoderConfig::new(codec, 128, 128, 30, Acceleration::AllowSoftware);
        Encoder::new(config).unwrap()
    };
    let mut video = ReceiverVideo::new(VideoPlace {
        layer: 2,
        z: 1,
        program: "test",
    });
    let area = Rect::new(0, 0, 128, 128);
    let chroma = Chroma::Yuv420;
    video
        .replace(&mut engine, 0, area, (128, 128), encoder(), 1.0, chroma)
        .unwrap();
    // The layer shows, its first key frame sent.
    let layer = video.layer.as_mut().unwrap();
    (layer.started, layer.hidden, layer.pending) = (true, false, false);
    engine.commit(0, 0).unwrap();
    // A new bit rate: a new encoder of the same size takes over.
    video
        .rescale_coded(&mut engine, encoder(), (128, 128), 0.5)
        .unwrap();
    let layer = video.layer.as_ref().unwrap();
    assert!(layer.started && !layer.hidden, "the layer goes on showing");
    let queued = engine.commit(0, 0).unwrap();
    assert!(
        !queued
            .iter()
            .any(|m| matches!(m, Message::VideoScale { .. } | Message::VideoMask { .. })),
        "no new scale or mask for the same size: {queued:?}"
    );
    // Its first picture is a key frame, the decoder's new start.
    let sent = video
        .send(&mut engine, |_, _, out| {
            out.clear();
            out.resize(128 * 128, 0x0020_4060);
            true
        })
        .unwrap();
    assert!(sent > 0);
    let frames = engine.commit(0, 0).unwrap();
    assert!(frames
        .iter()
        .any(|m| matches!(m, Message::VideoFrame { keyframe: true, .. })));
    assert!(!video.layer.as_ref().unwrap().rekey);
}

/// A layer of 512 by 512 shown in its tiles, its first key frame sent, for
/// a receiver that takes masks; `None` with no HEVC encoder here.
fn masked_layer(steady: bool) -> Option<(Engine, ReceiverVideo)> {
    let codec = Codec::Hevc;
    if !Encoder::available(codec, Acceleration::AllowSoftware) {
        eprintln!("no HEVC encoder here; skipped");
        return None;
    }
    let mut engine = Engine::new(EngineConfig {
        video: link_caps(caps::VIDEO_HEVC),
        ..EngineConfig::default()
    });
    engine
        .accept_hello(&Message::Hello {
            version: VERSION,
            role: Role::Receiver,
            caps: caps::ALL,
        })
        .unwrap();
    engine.add_output(0, 512, 512, 60_000).unwrap();
    let config = vitral_video::EncoderConfig::new(codec, 512, 512, 30, Acceleration::AllowSoftware);
    let mut video = ReceiverVideo::new(VideoPlace {
        layer: 2,
        z: 1,
        program: "test",
    });
    video.steady = steady;
    let (area, chroma) = (Rect::new(0, 0, 512, 512), Chroma::Yuv420);
    let encoder = Encoder::new(config).unwrap();
    video
        .replace(&mut engine, 0, area, (512, 512), encoder, 1.0, chroma)
        .unwrap();
    video.layer.as_mut().unwrap().hidden = false;
    assert_eq!(send(&mut engine, &mut video, 0), [true]);
    Some((engine, video))
}

/// Sends the layer's picture, all of `colour`; returns whether each frame
/// sent was a key frame.
fn send(engine: &mut Engine, video: &mut ReceiverVideo, colour: u32) -> Vec<bool> {
    video
        .send(engine, |_, _, out| {
            out.clear();
            out.resize(512 * 512, colour);
            true
        })
        .unwrap();
    let frames = engine.commit(0, 0).unwrap();
    frames
        .iter()
        .filter_map(|m| match m {
            Message::VideoFrame { keyframe, .. } => Some(*keyframe),
            _ => None,
        })
        .collect()
}

/// One look at the tiles, `touched` changed since the last.
fn look(engine: &mut Engine, video: &mut ReceiverVideo, touched: &[(u32, u32)]) {
    let now = Instant::now();
    video
        .follow_tiles(
            engine,
            (512, 512),
            (false, false),
            |_, _| (touched.to_vec(), Vec::new(), Vec::new(), Some(now)),
            now,
        )
        .unwrap();
}

#[test]
fn a_scene_change_goes_as_a_key_frame_where_the_link_varies() {
    // 16 by 16 tiles: all of them, and a film of 8 by 6.
    let block = |columns: u32, rows: u32| -> Vec<(u32, u32)> {
        (0..rows)
            .flat_map(|r| (0..columns).map(move |c| (c, r)))
            .collect()
    };
    let (all, film) = (block(16, 16), block(8, 6));
    for steady in [true, false] {
        let Some((mut engine, mut video)) = masked_layer(steady) else {
            return;
        };
        look(&mut engine, &mut video, &[]);
        // A film in a corner: a change from the last picture.
        look(&mut engine, &mut video, &film);
        assert_eq!(send(&mut engine, &mut video, 0x0010_2030), [false]);
        // The page switched: every tile changed at once.
        look(&mut engine, &mut video, &all);
        assert_eq!(video.shown_tiles(), 256);
        let keyframe = send(&mut engine, &mut video, 0x00c0_d0e0);
        assert_eq!(keyframe, [steady], "steady: {steady}");
        // The film goes on: changes from that picture again.
        look(&mut engine, &mut video, &all);
        assert_eq!(send(&mut engine, &mut video, 0x00c0_d0e1), [false]);
    }
}

#[test]
fn a_steady_layer_follows_a_crowded_link_at_once_and_a_free_one_by_steps() {
    let Some((_, mut video)) = masked_layer(true) else {
        return;
    };
    let settings = VideoSettings {
        acceleration: Some(Acceleration::AllowSoftware),
        fps: 30,
        steady: true,
    };
    let layer = video.layer.as_mut().unwrap();
    // The link allows twice as much: the encoder keeps its bit rate for now.
    assert!(scale::rescaled(layer, Codec::Hevc, settings, 2.0, "test"));
    assert_eq!((layer.scale, layer.active_scale), (2.0, 1.0));
    // Crowded: a quarter, at once.
    assert!(scale::rescaled(layer, Codec::Hevc, settings, 0.25, "test"));
    assert_eq!((layer.scale, layer.active_scale), (0.25, 0.25));
}

#[test]
fn a_page_shown_while_frames_waited_goes_as_one_video_picture_where_the_link_varies() {
    let all: Vec<(u32, u32)> = (0..16).flat_map(|r| (0..16).map(move |c| (c, r))).collect();
    let screen = Rect::new(0, 0, 512, 512);
    for steady in [true, false] {
        let Some((mut engine, mut video)) = masked_layer(steady) else {
            return;
        };
        // A still page: the layer rests, hidden.
        look(&mut engine, &mut video, &[]);
        video.layer.as_mut().unwrap().hidden = true;
        look(&mut engine, &mut video, &[]);
        // A tab switched while flow control held the frames: by the next
        // look, the picture that changed it all is no burst any more.
        let starts = video.missed_burst(|_, _| (all.clone(), Some(Instant::now())));
        let moving = Moving {
            starts,
            ..Moving::default()
        };
        video.rest(&mut engine, Instant::now(), moving).unwrap();
        look(&mut engine, &mut video, &all);
        if steady {
            // One video picture, nothing of it in exact bands.
            assert_eq!(video.shown_tiles(), 256);
            assert!(video.outside(screen).is_empty());
            assert_eq!(send(&mut engine, &mut video, 0x00c0_d0e0), [true]);
        } else {
            assert_eq!(video.shown_tiles(), 0);
            assert_eq!(video.outside(screen), [screen]);
        }
    }
}
