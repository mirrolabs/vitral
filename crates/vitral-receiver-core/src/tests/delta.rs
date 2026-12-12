// SPDX-License-Identifier: AGPL-3.0-only
//! Delta updates: added to the layer's pixels exactly, and refused cleanly
//! without their feature, outside their layer, or malformed.

use super::*;

/// A receiver that negotiated `first` and, from the sender's `Features`,
/// the second word `more`, with a 4 by 3 output and a 4 by 3 visible layer
/// 1 holding `base`.
fn with_layer(first: u32, more: Option<u32>, base: &[u32]) -> Receiver {
    let mut r = Receiver::with_caps(Limits::default(), caps::ALL).with_more_caps(caps::more::DELTA);
    r.handle(sender_hello(first)).unwrap();
    if let Some(more) = more {
        r.handle(Message::Features { caps: more }).unwrap();
    }
    for msg in [
        Message::OutputConfig {
            output: 0,
            width: 4,
            height: 3,
            refresh_mhz: 60_000,
        },
        Message::LayerCreate {
            layer: 1,
            output: 0,
            width: 4,
            height: 3,
        },
        Message::LayerPlace {
            layer: 1,
            x: 0,
            y: 0,
            z: 0,
            visible: true,
        },
        Message::LayerUpdate {
            layer: 1,
            rect: Rect::new(0, 0, 4, 3),
            encoding: Encoding::Raw,
            data: raw(base),
        },
    ] {
        r.handle(msg).unwrap();
    }
    r
}

/// A delta update of `rect` in `layer` with `data`.
fn delta(layer: u32, rect: Rect, data: Vec<u8>) -> Message {
    Message::LayerUpdate {
        layer,
        rect,
        encoding: Encoding::Delta,
        data,
    }
}

/// What output 0 shows after a commit.
fn shown(r: &mut Receiver) -> Vec<u32> {
    r.handle(Message::Commit {
        output: 0,
        seq: 1,
        sent_us: 0,
    })
    .unwrap();
    let mut out = Vec::new();
    r.present(0, &mut out).unwrap();
    out
}

const BASE: [u32; 12] = [
    0x0000_0000,
    0x00ff_ffff,
    0x0010_2030,
    0x00ff_0000,
    0x0080_8080,
    0x0001_0203,
    0x00fe_fefe,
    0x0000_ff00,
    0x0012_3456,
    0x0065_4321,
    0x0000_00ff,
    0x00aa_bbcc,
];

#[test]
fn a_delta_adds_its_differences_byte_by_byte() {
    let mut r = with_layer(caps::ALL, Some(caps::more::DELTA), &BASE);
    assert_eq!(shown(&mut r), BASE);
    r.take_damage(0);
    // The middle 2 by 2: every byte one up, so 0xff wraps to 0x00.
    let rect = Rect::new(1, 1, 2, 2);
    let new = [0x0102_0304, 0x01ff_ffff, 0x0013_3557, 0x0166_4422];
    let old = [BASE[5], BASE[6], BASE[9], BASE[10]];
    let differences = vitral_codec::differences(&new, &old);
    let (inner, data) = vitral_codec::encode(&differences, 2, vitral_codec::Policy::PreferPacked);
    let data = [vec![inner as u8], data].concat();
    assert_eq!(r.handle(delta(1, rect, data)), Ok(None));
    let mut expected = BASE;
    expected[5] = new[0];
    expected[6] = new[1];
    expected[9] = new[2];
    expected[10] = new[3];
    assert_eq!(shown(&mut r), expected);
    // Only the area of the delta is drawn again.
    assert_eq!(r.take_damage(0), Some(rect));
}

#[test]
fn deltas_are_refused_without_their_feature() {
    let zeros = [vec![0], vec![0; 16]].concat();
    let rect = Rect::new(0, 0, 2, 2);
    let refused = |r: Result<_, ReceiverError>| matches!(r, Err(ReceiverError::NotNegotiated(_)));
    // No second word at all, or one without `DELTA`.
    let mut r = with_layer(caps::ALL & !caps::MORE, None, &BASE);
    assert!(refused(r.handle(delta(1, rect, zeros.clone()))));
    let mut r = with_layer(caps::ALL, Some(caps::more::WINDOWS), &BASE);
    assert!(refused(r.handle(delta(1, rect, zeros.clone()))));
    // An inner encoding the link did not negotiate.
    let mut r = with_layer(caps::ALL & !caps::LZ4, Some(caps::more::DELTA), &BASE);
    let lz4 = [vec![1], lz4_size(16)].concat();
    assert!(refused(r.handle(delta(1, rect, lz4))));
    assert_eq!(shown(&mut r), BASE, "nothing changed");
}

/// The size an LZ4 update states before its block, with no block after.
fn lz4_size(bytes: u32) -> Vec<u8> {
    bytes.to_le_bytes().to_vec()
}

#[test]
fn deltas_outside_what_the_receiver_holds_are_refused() {
    let zeros = |n: usize| [vec![0], vec![0; n * 4]].concat();
    let mut r = with_layer(caps::ALL, Some(caps::more::DELTA), &BASE);
    assert_eq!(
        r.handle(delta(9, Rect::new(0, 0, 2, 2), zeros(4))),
        Err(ReceiverError::UnknownLayer(9))
    );
    for rect in [
        Rect::new(3, 0, 2, 2),
        Rect::new(0, 2, 1, 2),
        Rect::new(0, 0, 0, 3),
    ] {
        assert_eq!(
            r.handle(delta(1, rect, zeros(rect.area() as usize))),
            Err(ReceiverError::OutOfBounds),
            "{rect:?}"
        );
    }
    // A video layer takes no pixels, as differences or otherwise.
    let mut r = Receiver::with_caps(Limits::default(), caps::ALL).with_more_caps(caps::more::DELTA);
    r.handle(sender_hello(caps::ALL)).unwrap();
    r.handle(Message::Features {
        caps: caps::more::DELTA,
    })
    .unwrap();
    r.handle(Message::OutputConfig {
        output: 0,
        width: 4,
        height: 4,
        refresh_mhz: 0,
    })
    .unwrap();
    r.handle(Message::VideoCreate {
        layer: 2,
        output: 0,
        width: 4,
        height: 4,
        codec: Codec::Av1,
        chroma: Chroma::Yuv420,
    })
    .unwrap();
    assert_eq!(
        r.handle(delta(2, Rect::new(0, 0, 2, 2), zeros(4))),
        Err(ReceiverError::IsVideoLayer(2))
    );
}

#[test]
fn malformed_deltas_are_refused_and_change_nothing() {
    let mut r = with_layer(caps::ALL, Some(caps::more::DELTA), &BASE);
    let rect = Rect::new(0, 0, 2, 2);
    for data in [
        vec![],
        vec![5, 0, 0, 0, 0],
        vec![200, 1, 2, 3],
        [vec![0], vec![1; 15]].concat(),
        [vec![1], u32::MAX.to_le_bytes().to_vec(), vec![0; 4]].concat(),
        vec![4, 7, 0],
    ] {
        assert!(
            matches!(
                r.handle(delta(1, rect, data.clone())),
                Err(ReceiverError::Codec(_))
            ),
            "{data:?}"
        );
    }
    assert_eq!(shown(&mut r), BASE);
}
