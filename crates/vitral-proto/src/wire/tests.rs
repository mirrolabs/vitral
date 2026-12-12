// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use super::*;
use crate::{AudioCodec, Chroma, Codec, Encoding, Message, Rect, Role, MAX_DIMENSION, VERSION};

mod audio;
mod finger_scroll;
mod framing;
mod pen;
mod screens;
mod windows;

fn samples() -> Vec<Message> {
    vec![
        Message::Goodbye {
            reason: crate::goodbye::REPLACED,
        },
        Message::ScreenSize {
            width: 2048,
            height: 1536,
        },
        Message::DisplayRate { hz: 120 },
        Message::VideoCreate {
            layer: 9,
            output: 1,
            width: 640,
            height: 360,
            codec: Codec::Vp9,
            chroma: Chroma::Yuv420,
        },
        Message::VideoCreate {
            layer: 10,
            output: 1,
            width: 1920,
            height: 1080,
            codec: Codec::Hevc,
            chroma: Chroma::Yuv444,
        },
        Message::VideoFrame {
            layer: 9,
            keyframe: true,
            data: vec![0x82, 0x49, 0x83, 0x42, 0x00],
        },
        Message::VideoKeyframeRequest { layer: 9 },
        Message::AudioStart {
            codec: AudioCodec::Opus,
            channels: 2,
            frame_us: 10_000,
            key: None,
        },
        Message::AudioStart {
            codec: AudioCodec::Opus,
            channels: 1,
            frame_us: 20_000,
            key: Some([7; 32]),
        },
        Message::AudioPacket {
            seq: u32::MAX,
            captured_us: 1_234_567,
            data: vec![0xfc, 0xff, 0xfe],
        },
        Message::AudioWant { play: true },
        Message::AudioOwner {
            state: crate::audio_owner::ELSEWHERE,
            name: "iPad · Safari".into(),
        },
        Message::Report {
            text: "no picture for 2.1 s".into(),
        },
        Message::Check {
            output: 1,
            seq: 77,
            hash: 0xDEAD_BEEF_0123_4567,
        },
        Message::VideoMask {
            layer: 9,
            tile: 32,
            bits: vec![0b1010_0101, 0b11],
        },
        Message::VideoScale {
            layer: 9,
            width: 1664,
            height: 1040,
        },
        Message::CursorLane { key: [0x5a; 32] },
        Message::Hello {
            version: VERSION,
            role: Role::Sender,
            caps: 3,
        },
        Message::OutputConfig {
            output: 1,
            width: 1920,
            height: 1080,
            refresh_mhz: 60_000,
        },
        Message::LayerCreate {
            layer: 7,
            output: 1,
            width: 800,
            height: 600,
        },
        Message::LayerDestroy { layer: 7 },
        Message::LayerPlace {
            layer: 7,
            x: -20,
            y: 40,
            z: -3,
            visible: true,
        },
        Message::LayerUpdate {
            layer: 7,
            rect: Rect::new(1, 2, 2, 1),
            encoding: Encoding::Raw,
            data: vec![1, 2, 3, 4, 5, 6, 7, 8],
        },
        Message::LayerUpdate {
            layer: 7,
            rect: Rect::new(0, 0, 100, 100),
            encoding: Encoding::Lz4,
            data: vec![9; 17],
        },
        Message::LayerCopy {
            layer: 7,
            src: Rect::new(0, 20, 800, 580),
            dst_x: 0,
            dst_y: 0,
        },
        Message::TileKeep {
            layer: 7,
            src: Rect::new(64, 128, 64, 40),
            slot: 1023,
        },
        Message::TileDraw {
            slot: 5,
            layer: 7,
            dst_x: 192,
            dst_y: 0,
        },
        Message::LayerBlend {
            layer: 7,
            rect: Rect::new(0, 0, 64, 64),
            alpha: 128,
            beta: [-12, 0, 255],
        },
        Message::Certificates {
            hashes: vec![[7; 32], [9; 32]],
        },
        Message::CursorDensity { density: 3 },
        Message::CursorImage {
            width: 2,
            height: 1,
            hot_x: 1,
            hot_y: 0,
            pixels: vec![0xff00_0000, 0xffff_ffff],
        },
        Message::CursorMove {
            output: 1,
            x: 5,
            y: -1,
            visible: false,
        },
        Message::CursorShape {
            name: "nwse-resize".into(),
        },
        Message::Commit {
            output: 1,
            seq: 42,
            sent_us: 123_456,
        },
        Message::Ack {
            output: 1,
            seq: 42,
            sent_us: 123_456,
        },
        Message::PointerMotion {
            output: 1,
            x: -4,
            y: 700,
        },
        Message::PointerButton {
            button: crate::buttons::RIGHT,
            pressed: true,
        },
        Message::PointerAxis {
            horizontal: 0,
            vertical: -120,
        },
        Message::Key {
            key: 30,
            pressed: false,
        },
        Message::Touch {
            output: 0,
            id: 7,
            phase: crate::touch::MOVE,
            x: 320,
            y: -2,
            size: 24,
        },
        Message::FingerScroll {
            output: 0,
            phase: crate::finger_scroll::MOVE,
            horizontal: -300,
            vertical: 1 << 20,
        },
        Message::Pen {
            output: 1,
            phase: crate::pen::MOVE,
            x: 640,
            y: -3,
            pressure: 40_000,
            tilt_x: -45,
            tilt_y: 90,
            twist: 359,
            buttons: crate::pen::BARREL | crate::pen::ERASER,
        },
        Message::Text {
            text: "ñandú @ 10 €".into(),
        },
        Message::Caret {
            output: 0,
            x: 412,
            y: -3,
            width: 2,
            height: 18,
        },
    ]
}

#[test]
fn text_is_checked() {
    let text = |text: &str| {
        let mut b = vec![super::ty::TEXT];
        b.extend_from_slice(&(text.len() as u16).to_le_bytes());
        b.extend_from_slice(text.as_bytes());
        decode(&b)
    };
    assert!(text("hola").is_ok());
    assert!(text("").is_err(), "empty");
    assert!(text("a\nb").is_err(), "a control character");
    assert!(text(&"x".repeat(crate::MAX_TEXT + 1)).is_err(), "too long");
    let mut bad = vec![super::ty::TEXT, 2, 0];
    bad.extend_from_slice(&[0xff, 0xfe]);
    assert!(decode(&bad).is_err(), "not UTF-8");
}

#[test]
fn an_unknown_touch_phase_is_rejected() {
    let mut b = encode(&Message::Touch {
        output: 0,
        id: 1,
        phase: crate::touch::UP,
        x: 0,
        y: 0,
        size: 0,
    });
    // The phase follows the type, the output and the id.
    b[1 + 2 + 4] = crate::touch::LAST + 1;
    assert!(matches!(decode(&b), Err(DecodeError::Invalid(_))));
}

#[test]
fn video_messages_are_checked() {
    let create = |width: u32, codec: u8| {
        let mut b = encode(&Message::VideoCreate {
            layer: 1,
            output: 0,
            width,
            height: 2,
            codec: Codec::Av1,
            chroma: Chroma::Yuv420,
        });
        *b.last_mut().unwrap() = codec;
        decode(&b)
    };
    assert!(create(4, 0).is_ok());
    assert!(create(3, 0).is_err(), "an odd width");
    assert!(create(4, 3).is_ok(), "HEVC");
    assert!(create(4, 4).is_err(), "an unknown codec");
    // The highest bit says 4:4:4, for AV1 and HEVC only.
    let chroma = |codec| match create(4, codec) {
        Ok(Message::VideoCreate { chroma, .. }) => Some(chroma),
        _ => None,
    };
    assert_eq!(chroma(0x80), Some(Chroma::Yuv444), "AV1 in 4:4:4");
    assert_eq!(chroma(0x83), Some(Chroma::Yuv444), "HEVC in 4:4:4");
    assert_eq!(chroma(3), Some(Chroma::Yuv420));
    assert!(create(4, 0x81).is_err(), "VP9 in 4:4:4");
    assert!(create(4, 0x82).is_err(), "H.264 in 4:4:4");
    assert!(create(4, 0x84).is_err(), "an unknown codec in 4:4:4");
    let empty = encode(&Message::VideoFrame {
        layer: 1,
        keyframe: true,
        data: Vec::new(),
    });
    assert!(decode(&empty).is_err(), "an empty frame");
    let odd_scale = encode(&Message::VideoScale {
        layer: 1,
        width: 641,
        height: 360,
    });
    assert!(decode(&odd_scale).is_err(), "odd scaled width");
    let zero_scale = encode(&Message::VideoScale {
        layer: 1,
        width: 0,
        height: 360,
    });
    assert!(decode(&zero_scale).is_err(), "zero scaled width");
}

#[test]
fn a_cursor_name_too_long_is_cut_and_refused() {
    let msg = Message::CursorShape {
        name: "a".repeat(300),
    };
    let bytes = encode(&msg);
    // Type, length, then exactly as many bytes as the length says.
    assert_eq!(bytes.len(), 2 + usize::from(bytes[1]));
    assert!(decode(&bytes).is_err());
}

#[test]
fn every_message_round_trips() {
    for msg in samples() {
        let bytes = encode(&msg);
        assert_eq!(decode(&bytes).unwrap(), msg, "{}", msg.kind());
    }
}

#[test]
fn every_truncation_is_rejected() {
    for msg in samples() {
        let bytes = encode(&msg);
        for cut in 0..bytes.len() {
            // A start cut before its key is a start without one: the
            // frame's length tells them apart.
            if matches!(msg, Message::AudioStart { key: Some(_), .. }) && cut == 7 {
                continue;
            }
            assert!(
                decode(&bytes[..cut]).is_err(),
                "{} cut at {cut}",
                msg.kind()
            );
        }
    }
}

#[test]
fn trailing_bytes_are_rejected() {
    let mut bytes = encode(&Message::LayerDestroy { layer: 1 });
    bytes.push(0);
    assert_eq!(decode(&bytes), Err(DecodeError::TrailingBytes(1)));
}

#[test]
fn invalid_fields_are_rejected() {
    assert_eq!(decode(&[0xee]), Err(DecodeError::UnknownType(0xee)));
    let mut bad_bool = encode(&Message::CursorMove {
        output: 0,
        x: 0,
        y: 0,
        visible: true,
    });
    *bad_bool.last_mut().unwrap() = 2;
    assert!(matches!(decode(&bad_bool), Err(DecodeError::Invalid(_))));
    let too_big = encode(&Message::LayerCreate {
        layer: 1,
        output: 0,
        width: MAX_DIMENSION + 1,
        height: 1,
    });
    assert!(matches!(decode(&too_big), Err(DecodeError::Invalid(_))));
    let raw_mismatch = encode(&Message::LayerUpdate {
        layer: 1,
        rect: Rect::new(0, 0, 2, 2),
        encoding: Encoding::Raw,
        data: vec![0; 4],
    });
    assert!(matches!(
        decode(&raw_mismatch),
        Err(DecodeError::Invalid(_))
    ));
    assert!(matches!(decode(&[0x05, 0]), Err(DecodeError::Invalid(_))));
    let mut seventeen = vec![0x05, 17];
    seventeen.extend([0u8; 17 * 32]);
    assert!(matches!(decode(&seventeen), Err(DecodeError::Invalid(_))));
    // A display's rate is 1 to 1000 pictures a second.
    for hz in [0u16, 1001, u16::MAX] {
        let rate = encode(&Message::DisplayRate { hz });
        assert!(matches!(decode(&rate), Err(DecodeError::Invalid(_))));
    }
    for density in [0u8, 5, 255] {
        assert!(matches!(
            decode(&[0x24, density]),
            Err(DecodeError::Invalid(_))
        ));
    }
    for bad in ["", "Text", "text cursor", &"a".repeat(33)] {
        let mut payload = vec![0x22, bad.len() as u8];
        payload.extend_from_slice(bad.as_bytes());
        assert!(
            matches!(decode(&payload), Err(DecodeError::Invalid(_))),
            "{bad:?}"
        );
    }
}

#[test]
fn frames_round_trip_and_end_cleanly() {
    let mut stream = Vec::new();
    for msg in samples() {
        write_frame(&mut stream, &encode(&msg)).unwrap();
    }
    let mut reader = stream.as_slice();
    let mut seen = Vec::new();
    while let Some(frame) = read_frame(&mut reader).unwrap() {
        seen.push(decode(&frame).unwrap());
    }
    assert_eq!(seen, samples());
}

#[test]
fn oversized_frame_length_is_rejected() {
    let mut stream = ((MAX_FRAME_LEN + 1) as u32).to_le_bytes().to_vec();
    stream.extend_from_slice(&[0; 8]);
    assert!(read_frame(&mut stream.as_slice()).is_err());
}

#[test]
fn tiles_beyond_the_slots_or_the_size_are_refused() {
    use crate::{TILE, TILE_SLOTS_4K};
    let refused = [
        Message::TileKeep {
            layer: 1,
            src: Rect::new(0, 0, TILE + 1, 8),
            slot: 0,
        },
        Message::TileKeep {
            layer: 1,
            src: Rect::new(0, 0, 0, 8),
            slot: 0,
        },
        Message::TileKeep {
            layer: 1,
            src: Rect::new(0, 0, 8, 8),
            slot: TILE_SLOTS_4K,
        },
        Message::TileDraw {
            slot: TILE_SLOTS_4K,
            layer: 1,
            dst_x: 0,
            dst_y: 0,
        },
    ];
    for msg in refused {
        assert!(decode(&encode(&msg)).is_err(), "{msg:?}");
    }
    let ext = Message::TileDraw {
        slot: TILE_SLOTS_4K - 1,
        layer: 1,
        dst_x: 0,
        dst_y: 0,
    };
    assert_eq!(decode(&encode(&ext)).unwrap(), ext);
}

#[test]
fn a_blend_beyond_its_limits_is_refused() {
    for (alpha, beta) in [(513, [0, 0, 0]), (256, [256, 0, 0]), (256, [0, -256, 0])] {
        let msg = Message::LayerBlend {
            layer: 1,
            rect: Rect::new(0, 0, 8, 8),
            alpha,
            beta,
        };
        assert!(decode(&encode(&msg)).is_err(), "{msg:?}");
    }
}

#[test]
fn a_blend_is_the_same_integer_arithmetic_everywhere() {
    use crate::blend;
    // Half as bright: 200 becomes 100; a dark tint added: clamped at 0.
    assert_eq!(blend(0xff_c8_64_00, 128, [0, 0, 0]), 0xff_64_32_00);
    assert_eq!(blend(0x00_10_10_10, 256, [-32, 0, 5]), 0x00_00_10_15);
    // Twice as bright, clamped at 255.
    assert_eq!(blend(0x00_c8_01_00, 512, [0, 0, 0]), 0x00_ff_02_00);
}

#[test]
fn a_picture_hash_leaves_alpha_out_and_sees_every_pixel() {
    use crate::picture_hash;
    let a = [0xFF11_2233u32, 0xFF44_5566];
    assert_eq!(picture_hash(a), picture_hash([0x0011_2233, 0x8044_5566]));
    assert_ne!(picture_hash(a), picture_hash([0xFF11_2233, 0xFF44_5567]));
    assert_ne!(picture_hash(a), picture_hash([0xFF44_5566, 0xFF11_2233]));
}
