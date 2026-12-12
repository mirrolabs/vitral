// SPDX-License-Identifier: AGPL-3.0-only
//! Updates that change little go as deltas where both peers announced
//! them, and the receiver ends with exactly the sender's pixels.

use vitral_proto::{caps, Encoding, Message, Rect};
use vitral_receiver_core::{Limits, Receiver};

use crate::{Engine, EngineConfig};

const WIDTH: u32 = 640;
const HEIGHT: u32 = 120;

/// An engine and a receiver after the handshake, the receiver announcing
/// the second word `more`, with a [`WIDTH`] by [`HEIGHT`] output covered by
/// visible layer 1.
fn linked(more: u32) -> (Engine, Receiver) {
    let (width, height) = (WIDTH, HEIGHT);
    let mut engine = Engine::new(EngineConfig::default());
    let mut receiver = Receiver::new(Limits::default()).with_more_caps(more);
    receiver.handle(engine.hello()).unwrap();
    engine.accept_hello(&receiver.hello()).unwrap();
    if let Some(features) = engine.features() {
        receiver.handle(features).unwrap();
    }
    if let Some(Message::Features { caps }) = receiver.features() {
        engine.accept_features(caps).unwrap();
    }
    engine.add_output(0, width, height, 0).unwrap();
    engine.create_layer(1, 0, width, height).unwrap();
    let placement = vitral_proto::Placement {
        x: 0,
        y: 0,
        z: 0,
        visible: true,
    };
    engine.place_layer(1, placement).unwrap();
    (engine, receiver)
}

/// Sends `pixels` as the whole of layer 1, [`WIDTH`] by [`HEIGHT`], and
/// applies the frame; returns the encodings of its updates and their
/// bytes.
fn frame(engine: &mut Engine, receiver: &mut Receiver, pixels: &[u32]) -> (Vec<Encoding>, usize) {
    let (width, height) = (WIDTH, HEIGHT);
    engine
        .update_layer(1, Rect::new(0, 0, width, height), pixels)
        .unwrap();
    let (mut encodings, mut bytes) = (Vec::new(), 0);
    for msg in engine.commit(0, 0).unwrap() {
        if let Message::LayerUpdate { encoding, data, .. } = &msg {
            encodings.push(*encoding);
            bytes += data.len();
        }
        receiver.handle(msg).unwrap();
    }
    let mut shown = Vec::new();
    receiver.present(0, &mut shown).unwrap();
    assert!(shown == pixels, "the receiver shows the sender's pixels");
    (encodings, bytes)
}

/// Text-like content: words of grey glyph edges on white.
fn page(width: u32, height: u32, seed: u32) -> Vec<u32> {
    (0..width * height)
        .map(|i| {
            let (x, y) = (i % width, i / width);
            let h = (x / 9).wrapping_mul(2_654_435_761) ^ (y / 20).wrapping_mul(seed | 1);
            let ink = (h >> 13).wrapping_add(x * 7 + y * 3) % 5;
            let level = [255, 255, 200, 120, 40][ink as usize];
            if y % 20 >= 16 {
                0x00ff_ffff
            } else {
                level * 0x0001_0101
            }
        })
        .collect()
}

/// `pixels` with one pixel in `every` a level darker or lighter.
fn touched(pixels: &[u32], every: usize) -> Vec<u32> {
    let mut out = pixels.to_vec();
    for (i, p) in out.iter_mut().enumerate().step_by(every) {
        *p = if i % 2 == 0 && *p & 0xff > 0 {
            *p - 0x0001_0101
        } else if *p & 0xff < 0xff {
            *p + 0x0001_0101
        } else {
            *p
        };
    }
    out
}

#[test]
fn small_changes_go_as_deltas_and_stay_exact() {
    let (width, height) = (WIDTH, HEIGHT);
    let before = page(width, height, 3);
    let after = touched(&before, 47);
    let (mut engine, mut receiver) = linked(caps::more::DELTA);
    assert_ne!(engine.negotiated_more() & caps::more::DELTA, 0);
    let (first, _) = frame(&mut engine, &mut receiver, &before);
    assert!(!first.contains(&Encoding::Delta), "over black: {first:?}");
    let (encodings, delta_bytes) = frame(&mut engine, &mut receiver, &after);
    assert!(encodings.contains(&Encoding::Delta), "{encodings:?}");
    // The same change to a receiver that takes no deltas.
    let (mut engine, mut receiver) = linked(0);
    frame(&mut engine, &mut receiver, &before);
    let (encodings, plain_bytes) = frame(&mut engine, &mut receiver, &after);
    assert!(!encodings.contains(&Encoding::Delta));
    assert!(
        delta_bytes * 4 < plain_bytes,
        "{delta_bytes} vs {plain_bytes}"
    );
    // A new picture after a delta stays exact too.
    let (mut engine, mut receiver) = linked(caps::more::DELTA);
    for pixels in [&before, &after, &page(width, height, 11), &before] {
        frame(&mut engine, &mut receiver, pixels);
    }
    // Stopped, the same change goes plain.
    let (mut engine, mut receiver) = linked(caps::more::DELTA);
    frame(&mut engine, &mut receiver, &before);
    assert!(engine.stop_deltas(), "deltas went until now");
    let (encodings, _) = frame(&mut engine, &mut receiver, &after);
    assert!(!encodings.contains(&Encoding::Delta), "{encodings:?}");
    assert!(!engine.stop_deltas());
}

#[test]
fn deltas_are_announced_only_with_compressed_encodings() {
    let more = |policy| {
        let mut engine = Engine::new(EngineConfig {
            policy,
            ..EngineConfig::default()
        });
        let receiver = Receiver::new(Limits::default()).with_more_caps(caps::more::DELTA);
        engine.accept_hello(&receiver.hello()).unwrap();
        match engine.features() {
            Some(Message::Features { caps }) => caps,
            _ => 0,
        }
    };
    assert_eq!(more(vitral_codec::Policy::PreferLz4), caps::more::DELTA);
    assert_eq!(more(vitral_codec::Policy::RawOnly), 0);
}
