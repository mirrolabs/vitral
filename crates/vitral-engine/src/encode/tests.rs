// SPDX-License-Identifier: AGPL-3.0-only
//! Updates encoded in parallel bands and with each encoding come out exact.

use vitral_proto::{caps, Encoding, Message, Rect, Role, VERSION};

use crate::{Engine, EngineConfig};

mod delta;

#[test]
fn parallel_diff_and_encode_preserve_exact_bands() {
    let cfg = EngineConfig {
        max_update_bytes: 256 * 1024,
        ..EngineConfig::default()
    };
    let mut e = Engine::new(cfg);
    e.accept_hello(&Message::Hello {
        version: VERSION,
        role: Role::Receiver,
        caps: caps::ALL,
    })
    .unwrap();
    e.add_output(0, 640, 512, 60_000).unwrap();
    e.create_layer(1, 0, 640, 512).unwrap();
    let pixels: Vec<u32> = (0..640 * 512)
        .map(|i| (i as u32).wrapping_mul(2654435761))
        .collect();
    assert_eq!(
        e.update_layer(1, Rect::new(0, 0, 640, 512), &pixels)
            .unwrap(),
        Some(Rect::new(0, 0, 640, 512))
    );
    let msgs = e.commit(0, 0).unwrap();
    let updates: Vec<_> = msgs
        .iter()
        .filter(|m| matches!(m, Message::LayerUpdate { .. }))
        .collect();
    assert!(updates.len() >= 5);
    assert_eq!(
        e.update_layer(1, Rect::new(0, 0, 640, 512), &pixels)
            .unwrap(),
        None
    );
}

#[test]
fn filtered_updates_round_trip_to_the_same_pixels() {
    let mut e = Engine::new(EngineConfig::default());
    e.accept_hello(&Message::Hello {
        version: VERSION,
        role: Role::Receiver,
        caps: caps::ALL,
    })
    .unwrap();
    e.add_output(0, 64, 40, 0).unwrap();
    e.create_layer(1, 0, 64, 40).unwrap();
    let patterns = [
        (0..64 * 40).map(|i| 0x0010_2030 + i).collect::<Vec<u32>>(),
        (0..64 * 40)
            .map(|i| (i as u32).wrapping_mul(2_654_435_761) & 0x00ff_ffff)
            .collect::<Vec<u32>>(),
    ];
    for pixels in patterns {
        e.update_layer(1, Rect::new(0, 0, 64, 40), &pixels).unwrap();
        let mut image = vec![0u32; 64 * 40];
        for msg in e.commit(0, 0).unwrap() {
            match msg {
                Message::LayerCopy {
                    src, dst_x, dst_y, ..
                } => vitral_codec::copy_rect(&mut image, 64, src, dst_x, dst_y),
                Message::LayerUpdate {
                    rect,
                    encoding,
                    data,
                    ..
                } => {
                    let decoded =
                        vitral_codec::decode(encoding, &data, rect.area() as usize, rect.w)
                            .unwrap();
                    for row in 0..rect.h {
                        let dst = ((rect.y + row) * 64 + rect.x) as usize;
                        let src = (row * rect.w) as usize;
                        image[dst..dst + rect.w as usize]
                            .copy_from_slice(&decoded[src..src + rect.w as usize]);
                    }
                }
                _ => {}
            }
        }
        assert_eq!(image, pixels);
    }
}

/// The pixels a receiver ends with after `msgs`, over a layer of `width`
/// by `height`, and the encodings of their updates.
fn apply(msgs: Vec<Message>, (width, height): (u32, u32)) -> (Vec<u32>, Vec<Encoding>) {
    let mut image = vec![0u32; (width * height) as usize];
    let mut encodings = Vec::new();
    for msg in msgs {
        if let Message::LayerUpdate {
            rect,
            encoding,
            data,
            ..
        } = msg
        {
            let decoded =
                vitral_codec::decode(encoding, &data, rect.area() as usize, rect.w).unwrap();
            for row in 0..rect.h {
                let dst = ((rect.y + row) * width + rect.x) as usize;
                let src = (row * rect.w) as usize;
                image[dst..dst + rect.w as usize]
                    .copy_from_slice(&decoded[src..src + rect.w as usize]);
            }
            encodings.push(encoding);
        }
    }
    (image, encodings)
}

#[test]
fn large_updates_go_as_zstandard_when_asked_and_both_peers_take_it() {
    // Translucent blocks over a gradient: costly for LZ4, as on a site.
    let (width, height) = (256, 128);
    let pixels: Vec<u32> = (0..width * height)
        .map(|i| {
            let (x, y) = (i % width, i / width);
            let block = if x % 11 < 9 && y % 11 < 9 {
                40 + (x / 11 * 7 + y / 11 * 13) % 90
            } else {
                0
            };
            ((x / 2 + block) << 16) | ((y / 2 + block) << 8) | ((x + y) / 4 + block)
        })
        .collect();
    for (receiver_caps, compact, zstd) in [
        (caps::ALL & !caps::PACKED, true, true),
        (caps::ALL & !caps::PACKED, false, false),
        (caps::ALL & !(caps::ZSTD | caps::PACKED), true, false),
    ] {
        let mut e = Engine::new(EngineConfig::default());
        e.set_compact(compact);
        e.accept_hello(&Message::Hello {
            version: VERSION,
            role: Role::Receiver,
            caps: receiver_caps,
        })
        .unwrap();
        e.add_output(0, width, height, 0).unwrap();
        e.create_layer(1, 0, width, height).unwrap();
        e.update_layer(1, Rect::new(0, 0, width, height), &pixels)
            .unwrap();
        let (image, encodings) = apply(e.commit(0, 0).unwrap(), (width, height));
        assert_eq!(image, pixels);
        assert_eq!(encodings.contains(&Encoding::Zstd), zstd, "{encodings:?}");
    }

    // With PACKED negotiated, compact mode uses Packed (planar green-sub Zstd)
    // and produces strictly fewer wire bytes than legacy Zstd.
    let run = |receiver_caps| {
        let mut e = Engine::new(EngineConfig::default());
        e.set_compact(true);
        e.accept_hello(&Message::Hello {
            version: VERSION,
            role: Role::Receiver,
            caps: receiver_caps,
        })
        .unwrap();
        e.add_output(0, width, height, 0).unwrap();
        e.create_layer(1, 0, width, height).unwrap();
        e.update_layer(1, Rect::new(0, 0, width, height), &pixels)
            .unwrap();
        let msgs = e.commit(0, 0).unwrap();
        let bytes: usize = msgs
            .iter()
            .map(|m| match m {
                Message::LayerUpdate { data, .. } => data.len(),
                _ => 0,
            })
            .sum();
        let (image, encodings) = apply(msgs, (width, height));
        assert_eq!(image, pixels);
        (bytes, encodings)
    };
    let (legacy_bytes, legacy_enc) = run(caps::ALL & !caps::PACKED);
    let (packed_bytes, packed_enc) = run(caps::ALL);
    assert!(legacy_enc.contains(&Encoding::Zstd));
    assert!(packed_enc.contains(&Encoding::Packed));
    assert!(
        packed_bytes < legacy_bytes,
        "packed ({packed_bytes}) should beat legacy zstd ({legacy_bytes})"
    );
}
