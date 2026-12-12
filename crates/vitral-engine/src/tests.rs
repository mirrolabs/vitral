// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of the engine through its public interface.

use super::input::MAX_HELD;
use super::testing::connected;
use super::*;
use vitral_proto::Codec;

fn engine() -> Engine {
    let mut e = connected(EngineConfig::default(), caps::ALL);
    e.add_output(0, 100, 100, 60_000).unwrap();
    e.create_layer(1, 0, 10, 10).unwrap();
    e.commit(0, 0).unwrap();
    e
}

fn kinds(msgs: &[Message]) -> Vec<&'static str> {
    msgs.iter().map(Message::kind).collect()
}

#[test]
fn unchanged_state_sends_only_a_commit() {
    let mut e = engine();
    let place = Placement {
        x: 5,
        y: 5,
        z: 0,
        visible: true,
    };
    e.place_layer(1, place).unwrap();
    e.commit(0, 0).unwrap();
    e.place_layer(1, place).unwrap();
    assert_eq!(
        e.update_layer(1, Rect::new(0, 0, 10, 10), &[0; 100])
            .unwrap(),
        None
    );
    assert_eq!(kinds(&e.commit(0, 0).unwrap()), ["commit"]);
}

#[test]
fn moving_a_layer_sends_no_pixels() {
    let mut e = engine();
    e.place_layer(
        1,
        Placement {
            x: 50,
            y: 7,
            z: 1,
            visible: true,
        },
    )
    .unwrap();
    assert_eq!(kinds(&e.commit(0, 0).unwrap()), ["layer-place", "commit"]);
}

#[test]
fn update_is_trimmed_to_changed_pixels() {
    let mut e = engine();
    let mut pixels = vec![0; 100];
    pixels[3 * 10 + 4] = 1;
    pixels[6 * 10 + 2] = 2;
    let sent = e.update_layer(1, Rect::new(0, 0, 10, 10), &pixels).unwrap();
    assert_eq!(sent, Some(Rect::new(2, 3, 3, 4)));
}

#[test]
fn large_updates_are_split_into_bands() {
    let mut e = connected(
        EngineConfig {
            policy: Policy::RawOnly,
            max_update_bytes: 40 * 4,
            ..EngineConfig::default()
        },
        caps::ALL,
    );
    e.add_output(0, 100, 100, 60_000).unwrap();
    e.create_layer(1, 0, 10, 10).unwrap();
    e.update_layer(1, Rect::new(0, 0, 10, 10), &[9; 100])
        .unwrap();
    let msgs = e.commit(0, 0).unwrap();
    let updates = msgs
        .iter()
        .filter(|m| matches!(m, Message::LayerUpdate { .. }))
        .count();
    assert_eq!(updates, 3); // 4 + 4 + 2 rows
}

#[test]
fn cursor_jumps_the_queue() {
    let mut e = engine();
    e.update_layer(1, Rect::new(0, 0, 1, 1), &[5]).unwrap();
    e.move_cursor(0, 3, 4, true).unwrap();
    assert_eq!(
        kinds(&e.commit(0, 0).unwrap()),
        ["cursor-move", "layer-update", "commit"]
    );
}

#[test]
fn cursor_never_precedes_its_output() {
    let mut e = connected(EngineConfig::default(), caps::ALL);
    e.add_output(0, 10, 10, 60_000).unwrap();
    e.create_layer(1, 0, 4, 4).unwrap();
    e.move_cursor(0, 1, 1, true).unwrap();
    assert_eq!(
        kinds(&e.commit(0, 0).unwrap()),
        ["output-config", "cursor-move", "layer-create", "commit"]
    );
}

#[test]
fn invalid_calls_are_rejected() {
    let mut e = engine();
    assert_eq!(e.create_layer(1, 0, 5, 5), Err(EngineError::LayerExists(1)));
    assert_eq!(
        e.create_layer(2, 9, 5, 5),
        Err(EngineError::UnknownOutput(9))
    );
    assert_eq!(
        e.update_layer(1, Rect::new(5, 5, 6, 1), &[0; 6]),
        Err(EngineError::OutOfBounds)
    );
    assert!(matches!(
        e.update_layer(1, Rect::new(0, 0, 2, 2), &[0; 3]),
        Err(EngineError::PixelCount { .. })
    ));
    assert_eq!(
        e.copy_within_layer(1, Rect::new(0, 0, 10, 10), 1, 0),
        Err(EngineError::OutOfBounds)
    );
}

#[test]
fn nothing_is_sent_before_the_handshake() {
    let mut e = Engine::new(EngineConfig::default());
    assert_eq!(e.negotiated(), None);
    assert_eq!(
        e.add_output(0, 10, 10, 60_000),
        Err(EngineError::NotConnected)
    );
    assert_eq!(e.commit(0, 0), Err(EngineError::NotConnected));
}

#[test]
fn lz4_is_used_only_when_both_peers_support_it() {
    for (receiver_caps, compressed) in [(caps::ALL, true), (caps::LAYER_COPY, false)] {
        let mut e = connected(EngineConfig::default(), receiver_caps);
        e.add_output(0, 64, 64, 0).unwrap();
        e.create_layer(1, 0, 64, 64).unwrap();
        e.update_layer(1, Rect::new(0, 0, 64, 64), &[7; 64 * 64])
            .unwrap();
        let encodings: Vec<_> = e
            .commit(0, 0)
            .unwrap()
            .into_iter()
            .filter_map(|m| match m {
                Message::LayerUpdate { encoding, .. } => Some(encoding),
                _ => None,
            })
            .collect();
        assert!(encodings
            .iter()
            .all(|encoding| { compressed != matches!(encoding, vitral_proto::Encoding::Raw) }));
    }
}

#[test]
fn copies_become_pixel_updates_without_layer_copy() {
    let mut e = connected(EngineConfig::default(), caps::LZ4);
    e.add_output(0, 10, 10, 0).unwrap();
    e.create_layer(1, 0, 4, 4).unwrap();
    let pixels: Vec<u32> = (0..16).collect();
    e.update_layer(1, Rect::new(0, 0, 4, 4), &pixels).unwrap();
    e.commit(0, 0).unwrap();

    e.copy_within_layer(1, Rect::new(0, 1, 4, 3), 0, 0).unwrap();
    let msgs = e.commit(0, 0).unwrap();
    assert_eq!(kinds(&msgs), ["layer-update", "commit"]);
    let Message::LayerUpdate {
        rect,
        encoding,
        data,
        ..
    } = &msgs[0]
    else {
        unreachable!()
    };
    assert_eq!(*rect, Rect::new(0, 0, 4, 3));
    let sent = vitral_codec::decode(*encoding, data, 12, rect.w).unwrap();
    assert_eq!(sent, (4..16).collect::<Vec<u32>>());
}

#[test]
fn acknowledgements_track_frames_in_flight() {
    let mut e = engine(); // one commit already sent
    assert_eq!(e.unacknowledged(0), 1);
    e.commit(0, 0).unwrap();
    e.commit(0, 0).unwrap();
    assert_eq!(e.unacknowledged(0), 3);
    e.acknowledge(0, 2).unwrap();
    assert_eq!(e.unacknowledged(0), 1);
    // A late acknowledgement of an older frame changes nothing.
    e.acknowledge(0, 1).unwrap();
    assert_eq!(e.unacknowledged(0), 1);
    e.acknowledge(0, 3).unwrap();
    assert_eq!(e.unacknowledged(0), 0);
    assert_eq!(
        e.acknowledge(0, 4),
        Err(EngineError::InvalidAck { output: 0, seq: 4 })
    );
    assert_eq!(e.acknowledge(9, 1), Err(EngineError::UnknownOutput(9)));
    assert_eq!(e.unacknowledged(9), 0);
}

#[test]
fn input_is_accepted_only_when_negotiated() {
    let motion = Message::PointerMotion {
        output: 0,
        x: 1,
        y: 2,
    };
    // A sender that does not accept input.
    let mut e = engine();
    assert_eq!(
        e.check_input(&motion),
        Err(EngineError::UnexpectedMessage("pointer-motion"))
    );

    // A sender that does, with a receiver that sends input.
    let accepting = EngineConfig {
        accept_input: true,
        ..EngineConfig::default()
    };
    let mut e = connected(accepting, caps::ALL);
    e.add_output(0, 10, 10, 0).unwrap();
    assert_eq!(e.check_input(&motion), Ok(()));
    assert_eq!(
        e.check_input(&Message::PointerMotion {
            output: 3,
            x: 0,
            y: 0
        }),
        Err(EngineError::UnknownOutput(3))
    );
    assert_eq!(
        e.check_input(&Message::LayerDestroy { layer: 1 }),
        Err(EngineError::UnexpectedMessage("layer-destroy"))
    );

    // A receiver that does not send input.
    let mut e = connected(accepting, caps::LZ4);
    assert!(e
        .check_input(&Message::Key {
            key: 30,
            pressed: true
        })
        .is_err());
}

#[test]
fn held_keys_and_buttons_are_released_when_asked() {
    let accepting = EngineConfig {
        accept_input: true,
        ..EngineConfig::default()
    };
    let mut e = connected(accepting, caps::ALL);
    let key = |key, pressed| Message::Key { key, pressed };
    let button = |button, pressed| Message::PointerButton { button, pressed };
    for msg in [
        key(30, true),
        key(31, true),
        key(30, false),
        button(0x110, true),
    ] {
        e.check_input(&msg).unwrap();
    }
    // Held again, once: a key that repeats is still one key.
    e.check_input(&key(31, true)).unwrap();
    assert_eq!(e.release_held(), [button(0x110, false), key(31, false)]);
    assert_eq!(e.release_held(), []);

    // Codes that are no input event codes, and more keys than hands hold.
    assert_eq!(
        e.check_input(&key(0x300, true)),
        Err(EngineError::InvalidInput)
    );
    assert_eq!(
        e.check_input(&button(u32::MAX, false)),
        Err(EngineError::InvalidInput)
    );
    for code in 0..MAX_HELD as u32 {
        e.check_input(&key(code, true)).unwrap();
    }
    e.check_input(&key(0, true)).unwrap();
    assert_eq!(
        e.check_input(&key(700, true)),
        Err(EngineError::InvalidInput)
    );
    assert_eq!(e.release_held().len(), MAX_HELD);
}

#[test]
fn cursor_shapes_are_sent_once_and_validated() {
    let mut e = engine();
    e.set_cursor_shape("text").unwrap();
    e.set_cursor_shape("text").unwrap();
    assert_eq!(kinds(&e.commit(0, 0).unwrap()), ["cursor-shape", "commit"]);
    assert_eq!(
        e.set_cursor_shape("Not A Name"),
        Err(EngineError::InvalidCursorName)
    );
}

/// A page of distinct rows, 64 wide: row `y` holds values derived from `y`.
fn page(rows: std::ops::Range<u32>) -> Vec<u32> {
    rows.flat_map(|y| (0..64).map(move |x| (y * 7919 + x * 31) & 0x00ff_ffff))
        .collect()
}

#[test]
fn scrolled_content_is_copied_and_only_new_rows_are_sent() {
    let mut e = connected(EngineConfig::default(), caps::ALL);
    e.add_output(0, 100, 100, 60_000).unwrap();
    e.create_layer(1, 0, 64, 96).unwrap();
    e.update_layer(1, Rect::new(0, 0, 64, 96), &page(0..96))
        .unwrap();
    e.commit(0, 0).unwrap();

    // Scrolled down by 10 rows: rows 10..106 of the page are on screen.
    let sent = e
        .update_layer(1, Rect::new(0, 0, 64, 96), &page(10..106))
        .unwrap();
    assert_eq!(sent, Some(Rect::new(0, 86, 64, 10)));
    // The sender learns it scrolled, once.
    assert!(e.take_scrolled());
    assert!(!e.take_scrolled());
    let msgs = e.commit(0, 0).unwrap();
    assert_eq!(kinds(&msgs), ["layer-copy", "layer-update", "commit"]);
    assert!(matches!(
        msgs[0],
        Message::LayerCopy { src, dst_x: 0, dst_y: 0, .. } if src == Rect::new(0, 10, 64, 86)
    ));

    // And back up by 4 rows.
    let sent = e
        .update_layer(1, Rect::new(0, 0, 64, 96), &page(6..102))
        .unwrap();
    assert_eq!(sent, Some(Rect::new(0, 0, 64, 4)));
}

#[test]
fn separate_changes_are_sent_as_separate_bands() {
    let mut e = connected(EngineConfig::default(), caps::ALL);
    e.add_output(0, 100, 100, 60_000).unwrap();
    e.create_layer(1, 0, 64, 96).unwrap();
    let mut pixels = vec![0; 64 * 96];
    e.update_layer(1, Rect::new(0, 0, 64, 96), &pixels).unwrap();
    e.commit(0, 0).unwrap();
    pixels[2 * 64 + 5] = 1;
    pixels[90 * 64 + 60] = 1;
    e.update_layer(1, Rect::new(0, 0, 64, 96), &pixels).unwrap();
    let msgs = e.commit(0, 0).unwrap();
    assert_eq!(kinds(&msgs), ["layer-update", "layer-update", "commit"]);
}

#[test]
fn cursor_messages_can_be_sent_before_the_frame() {
    let mut e = connected(EngineConfig::default(), caps::ALL);
    e.add_output(0, 100, 100, 60_000).unwrap();
    e.move_cursor(0, 5, 5, true).unwrap();
    // The output is not described yet: the cursor waits for the frame.
    assert!(e.take_cursor().is_empty());
    e.commit(0, 0).unwrap();
    e.create_layer(1, 0, 10, 10).unwrap();
    e.move_cursor(0, 6, 7, true).unwrap();
    assert_eq!(kinds(&e.take_cursor()), ["cursor-move"]);
    assert_eq!(kinds(&e.commit(0, 0).unwrap()), ["layer-create", "commit"]);
}

#[test]
fn video_layers_send_the_frames_the_caller_encodes() {
    // Without a common codec there are no video layers.
    let mut plain = engine();
    assert_eq!(plain.video_codec(), None);
    assert_eq!(
        plain.create_video_layer(5, 0, 64, 32),
        Err(EngineError::NotNegotiated("video codec"))
    );

    let config = EngineConfig {
        video: caps::VIDEO_AV1 | caps::VIDEO_VP9,
        ..EngineConfig::default()
    };
    let mut e = connected(config, caps::VIDEO_VP9 | caps::VIDEO_H264);
    e.add_output(0, 640, 360, 60_000).unwrap();
    // The preferred codec both peers announced.
    assert_eq!(e.video_codec(), Some(Codec::Vp9));
    assert_eq!(
        e.create_video_layer(5, 0, 63, 32),
        Err(EngineError::InvalidSize)
    );
    assert_eq!(e.create_video_layer(5, 0, 64, 32), Ok(Codec::Vp9));
    assert_eq!(
        e.video_frame(5, false, vec![1]),
        Err(EngineError::KeyframeRequired(5))
    );
    e.video_frame(5, true, vec![1, 2]).unwrap();
    e.video_frame(5, false, vec![3]).unwrap();
    assert_eq!(
        e.update_layer(5, Rect::new(0, 0, 1, 1), &[0]),
        Err(EngineError::IsVideoLayer(5))
    );
    assert_eq!(
        kinds(&e.commit(0, 0).unwrap()),
        [
            "output-config",
            "video-create",
            "video-frame",
            "video-frame",
            "commit"
        ]
    );
    // A request for a key frame lasts until one is sent.
    e.keyframe_requested(5).unwrap();
    assert!(e.wants_keyframe(5));
    e.video_frame(5, false, vec![4]).unwrap();
    assert!(e.wants_keyframe(5));
    e.video_frame(5, true, vec![5]).unwrap();
    assert!(!e.wants_keyframe(5));
    // Requests for layers that are gone are ignored.
    e.keyframe_requested(99).unwrap();
    assert!(!e.wants_keyframe(99));
}
