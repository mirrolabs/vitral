// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of the receiver core through its public interface.

use vitral_proto::{Chroma, Codec, Encoding};

use super::draw::blend_straight;
use super::*;

mod cursor;
mod delta;
mod output;
mod packed;
mod tiles;
mod yuv444;

fn sender_hello(caps: u32) -> Message {
    Message::Hello {
        version: VERSION,
        role: Role::Sender,
        caps,
    }
}

fn connected(r: Receiver) -> Receiver {
    connected_with_caps(r, caps::ALL)
}

fn connected_with_caps(mut r: Receiver, caps: u32) -> Receiver {
    r.handle(sender_hello(caps)).unwrap();
    r
}

fn receiver() -> Receiver {
    let mut r = connected(Receiver::default());
    r.handle(Message::OutputConfig {
        output: 0,
        width: 4,
        height: 3,
        refresh_mhz: 60_000,
    })
    .unwrap();
    r
}

fn raw(pixels: &[u32]) -> Vec<u8> {
    vitral_codec::pixels_to_bytes(pixels)
}

#[test]
fn positions_at_the_ends_of_the_range_overflow_nothing() {
    for (x, y) in [
        (i32::MAX, i32::MAX),
        (i32::MIN, i32::MIN),
        (i32::MAX, i32::MIN),
    ] {
        let mut r = receiver();
        r.handle(Message::LayerCreate {
            layer: 1,
            output: 0,
            width: 2,
            height: 2,
        })
        .unwrap();
        r.handle(Message::LayerPlace {
            layer: 1,
            x,
            y,
            z: 0,
            visible: true,
        })
        .unwrap();
        r.handle(Message::LayerUpdate {
            layer: 1,
            rect: Rect::new(1, 1, 1, 1),
            encoding: Encoding::Raw,
            data: raw(&[7]),
        })
        .unwrap();
        r.handle(Message::LayerCopy {
            layer: 1,
            src: Rect::new(0, 0, 1, 1),
            dst_x: 1,
            dst_y: 1,
        })
        .unwrap();
        r.handle(Message::CursorImage {
            width: 2,
            height: 2,
            hot_x: 1,
            hot_y: 1,
            pixels: vec![0xffff_ffff; 4],
        })
        .unwrap();
        r.handle(Message::CursorMove {
            output: 0,
            x,
            y,
            visible: true,
        })
        .unwrap();
        r.handle(Message::Commit {
            output: 0,
            seq: 1,
            sent_us: 0,
        })
        .unwrap();
        let mut out = Vec::new();
        assert!(r.present(0, &mut out).is_some());
        let damage = r.take_damage(0);
        if let Some(area) = damage {
            assert!(r.present_rect(0, area, &mut out));
        }
    }
}

#[test]
fn layers_are_composed_in_z_order_and_clipped() {
    let mut r = receiver();
    for (id, color, x, z) in [(1u32, 0x11, 0, 1i16), (2, 0x22, 3, 0)] {
        r.handle(Message::LayerCreate {
            layer: id,
            output: 0,
            width: 2,
            height: 2,
        })
        .unwrap();
        r.handle(Message::LayerUpdate {
            layer: id,
            rect: Rect::new(0, 0, 2, 2),
            encoding: Encoding::Raw,
            data: raw(&[color; 4]),
        })
        .unwrap();
        r.handle(Message::LayerPlace {
            layer: id,
            x,
            y: 1,
            z,
            visible: true,
        })
        .unwrap();
    }
    let ev = r
        .handle(Message::Commit {
            output: 0,
            seq: 1,
            sent_us: 9,
        })
        .unwrap();
    assert_eq!(
        ev,
        Some(Event::Frame {
            output: 0,
            seq: 1,
            sent_us: 9
        })
    );
    assert_eq!(
        r.output(0).unwrap().pixels,
        [0, 0, 0, 0, 0x11, 0x11, 0, 0x22, 0x11, 0x11, 0, 0x22]
    );
}

#[test]
fn nothing_is_visible_before_commit() {
    let mut r = receiver();
    r.handle(Message::LayerCreate {
        layer: 1,
        output: 0,
        width: 4,
        height: 3,
    })
    .unwrap();
    r.handle(Message::LayerUpdate {
        layer: 1,
        rect: Rect::new(0, 0, 1, 1),
        encoding: Encoding::Raw,
        data: raw(&[7]),
    })
    .unwrap();
    r.handle(Message::LayerPlace {
        layer: 1,
        x: 0,
        y: 0,
        z: 0,
        visible: true,
    })
    .unwrap();
    assert_eq!(r.output(0).unwrap().pixels[0], 0);
    r.handle(Message::Commit {
        output: 0,
        seq: 1,
        sent_us: 0,
    })
    .unwrap();
    assert_eq!(r.output(0).unwrap().pixels[0], 7);
}

#[test]
fn hostile_messages_are_rejected() {
    let mut r = connected(Receiver::new(Limits {
        max_cache_bytes: 4 * 4 * 3 + 64,
        ..Limits::default()
    }));
    r.handle(Message::OutputConfig {
        output: 0,
        width: 4,
        height: 3,
        refresh_mhz: 0,
    })
    .unwrap();
    assert_eq!(
        r.handle(Message::LayerCreate {
            layer: 1,
            output: 0,
            width: 100,
            height: 100
        }),
        Err(ReceiverError::LimitExceeded("cache memory"))
    );
    r.handle(Message::LayerCreate {
        layer: 1,
        output: 0,
        width: 2,
        height: 2,
    })
    .unwrap();
    assert_eq!(
        r.handle(Message::LayerUpdate {
            layer: 1,
            rect: Rect::new(1, 1, 2, 2),
            encoding: Encoding::Raw,
            data: raw(&[0; 4])
        }),
        Err(ReceiverError::OutOfBounds)
    );
    assert_eq!(
        r.handle(Message::LayerCopy {
            layer: 1,
            src: Rect::new(0, 0, 2, 2),
            dst_x: 1,
            dst_y: 0
        }),
        Err(ReceiverError::OutOfBounds)
    );
    assert_eq!(
        r.handle(Message::LayerDestroy { layer: 5 }),
        Err(ReceiverError::UnknownLayer(5))
    );
    assert_eq!(
        r.handle(sender_hello(caps::ALL)),
        Err(ReceiverError::UnexpectedMessage("second hello"))
    );
}

#[test]
fn the_session_must_open_with_a_compatible_hello() {
    let mut r = Receiver::default();
    assert_eq!(
        r.handle(Message::Commit {
            output: 0,
            seq: 1,
            sent_us: 0
        }),
        Err(ReceiverError::HelloRequired)
    );
    assert_eq!(
        r.handle(Message::Hello {
            version: 99,
            role: Role::Sender,
            caps: 0
        }),
        Err(ReceiverError::UnsupportedVersion(99))
    );
    assert_eq!(
        r.handle(Message::Hello {
            version: VERSION,
            role: Role::Receiver,
            caps: 0
        }),
        Err(ReceiverError::UnexpectedRole)
    );
    assert_eq!(r.negotiated(), None);
}

#[test]
fn only_features_announced_by_both_peers_are_accepted() {
    // The receiver supports LZ4 only; the sender offers everything (every
    // bit is assigned since WINDOWS took the last).
    let mut r = Receiver::with_caps(Limits::default(), caps::LZ4);
    assert_eq!(
        r.hello(),
        Message::Hello {
            version: VERSION,
            role: Role::Receiver,
            caps: caps::LZ4
        }
    );
    assert_eq!(
        r.handle(sender_hello(u32::MAX)),
        Ok(Some(Event::Connected { caps: caps::LZ4 }))
    );
    r.handle(Message::OutputConfig {
        output: 0,
        width: 4,
        height: 4,
        refresh_mhz: 0,
    })
    .unwrap();
    r.handle(Message::LayerCreate {
        layer: 1,
        output: 0,
        width: 4,
        height: 4,
    })
    .unwrap();
    let (encoding, data) = vitral_codec::encode(&[3; 16], 4, vitral_codec::Policy::PreferLz4);
    assert_eq!(encoding, Encoding::Lz4);
    r.handle(Message::LayerUpdate {
        layer: 1,
        rect: Rect::new(0, 0, 4, 4),
        encoding,
        data,
    })
    .unwrap();
    assert_eq!(
        r.handle(Message::LayerCopy {
            layer: 1,
            src: Rect::new(0, 0, 2, 2),
            dst_x: 2,
            dst_y: 2
        }),
        Err(ReceiverError::NotNegotiated("layer-copy"))
    );

    // A sender without LZ4 must not send LZ4 data.
    let mut r = Receiver::default();
    r.handle(sender_hello(caps::LAYER_COPY)).unwrap();
    assert_eq!(r.negotiated(), Some(caps::LAYER_COPY));
    assert_eq!(
        r.handle(Message::LayerUpdate {
            layer: 1,
            rect: Rect::new(0, 0, 1, 1),
            encoding: Encoding::Lz4,
            data: vec![0; 8]
        }),
        Err(ReceiverError::NotNegotiated("lz4"))
    );
}

#[test]
fn video_layers_show_the_pictures_the_application_decodes() {
    let mut r = Receiver::with_caps(Limits::default(), caps::ALL);
    r.handle(sender_hello(caps::VIDEO_VP9)).unwrap();
    r.handle(Message::OutputConfig {
        output: 0,
        width: 4,
        height: 2,
        refresh_mhz: 0,
    })
    .unwrap();
    let create = |codec| Message::VideoCreate {
        layer: 7,
        output: 0,
        width: 2,
        height: 2,
        codec,
        chroma: Chroma::Yuv420,
    };
    // Only a negotiated codec.
    assert_eq!(
        r.handle(create(Codec::Av1)),
        Err(ReceiverError::NotNegotiated("video codec"))
    );
    assert_eq!(
        r.handle(create(Codec::Vp9)),
        Ok(Some(Event::VideoCreated {
            layer: 7,
            codec: Codec::Vp9,
            chroma: Chroma::Yuv420,
            width: 2,
            height: 2,
        }))
    );
    let frame = |keyframe| Message::VideoFrame {
        layer: 7,
        keyframe,
        data: vec![1, 2, 3],
    };
    // Decoding starts at a key frame.
    assert_eq!(
        r.handle(frame(false)),
        Err(ReceiverError::KeyframeRequired(7))
    );
    assert_eq!(
        r.handle(frame(true)),
        Ok(Some(Event::VideoFrame {
            layer: 7,
            keyframe: true,
            data: vec![1, 2, 3],
        }))
    );
    assert!(r.handle(frame(false)).is_ok());
    // Its pixels come only from the stream.
    let update = Message::LayerUpdate {
        layer: 7,
        rect: Rect::new(0, 0, 1, 1),
        encoding: Encoding::Raw,
        data: raw(&[1]),
    };
    assert_eq!(r.handle(update), Err(ReceiverError::IsVideoLayer(7)));
    // Before a decoded picture arrives, the layer underneath stays visible
    // rather than being overwritten with black zeros.
    r.handle(Message::LayerCreate {
        layer: 1,
        output: 0,
        width: 4,
        height: 2,
    })
    .unwrap();
    r.handle(Message::LayerUpdate {
        layer: 1,
        rect: Rect::new(0, 0, 4, 2),
        encoding: Encoding::Raw,
        data: raw(&[0x55; 8]),
    })
    .unwrap();
    r.handle(Message::LayerPlace {
        layer: 1,
        x: 0,
        y: 0,
        z: 0,
        visible: true,
    })
    .unwrap();
    r.handle(Message::LayerPlace {
        layer: 7,
        x: 2,
        y: 0,
        z: 1,
        visible: true,
    })
    .unwrap();
    r.handle(Message::Commit {
        output: 0,
        seq: 1,
        sent_us: 0,
    })
    .unwrap();
    assert_eq!(r.output(0).unwrap().pixels, [0x55; 8]);
    // Once a decoded picture is set, it is shown with the next commit.
    r.set_video_picture(7, &[0xa, 0xb, 0xc, 0xd]).unwrap();
    assert_eq!(
        r.set_video_picture(7, &[1]),
        Err(ReceiverError::OutOfBounds)
    );
    r.handle(Message::Commit {
        output: 0,
        seq: 2,
        sent_us: 0,
    })
    .unwrap();
    assert_eq!(
        r.output(0).unwrap().pixels,
        [0x55, 0x55, 0xa, 0xb, 0x55, 0x55, 0xc, 0xd]
    );
    assert_eq!(
        r.handle(Message::LayerDestroy { layer: 7 }),
        Ok(Some(Event::VideoDestroyed { layer: 7 }))
    );
}
