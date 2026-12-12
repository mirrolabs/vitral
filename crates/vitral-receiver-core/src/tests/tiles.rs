// SPDX-License-Identifier: AGPL-3.0-only
//! Tiles kept and drawn again, and what is refused.

use super::*;

/// A receiver with a 4 by 3 layer 1 of distinct pixels, shown.
fn with_layer(caps_: u32) -> Receiver {
    let mut r = Receiver::default();
    r.handle(sender_hello(caps_)).unwrap();
    r.handle(Message::OutputConfig {
        output: 0,
        width: 4,
        height: 3,
        refresh_mhz: 60_000,
    })
    .unwrap();
    r.handle(Message::LayerCreate {
        layer: 1,
        output: 0,
        width: 4,
        height: 3,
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
    let pixels: Vec<u32> = (1..=12).collect();
    r.handle(Message::LayerUpdate {
        layer: 1,
        rect: Rect::new(0, 0, 4, 3),
        encoding: Encoding::Raw,
        data: raw(&pixels),
    })
    .unwrap();
    r
}

fn shown(r: &mut Receiver) -> Vec<u32> {
    r.handle(Message::Commit {
        output: 0,
        seq: 1,
        sent_us: 0,
    })
    .unwrap();
    let mut out = Vec::new();
    assert!(r.present(0, &mut out).is_some());
    out.iter().map(|p| p & 0x00ff_ffff).collect()
}

#[test]
fn a_kept_tile_is_drawn_again_where_asked() {
    let mut r = with_layer(caps::ALL);
    r.handle(Message::TileKeep {
        layer: 1,
        src: Rect::new(0, 0, 2, 2),
        slot: 7,
    })
    .unwrap();
    // Overwritten meanwhile, then drawn back elsewhere.
    r.handle(Message::LayerUpdate {
        layer: 1,
        rect: Rect::new(0, 0, 2, 2),
        encoding: Encoding::Raw,
        data: raw(&[0; 4]),
    })
    .unwrap();
    r.handle(Message::TileDraw {
        slot: 7,
        layer: 1,
        dst_x: 2,
        dst_y: 1,
    })
    .unwrap();
    assert_eq!(shown(&mut r), [0, 0, 3, 4, 0, 0, 1, 2, 9, 10, 5, 6]);
}

#[test]
fn tiles_not_negotiated_empty_or_outside_are_refused() {
    let mut r = with_layer(caps::ALL & !caps::TILES);
    let keep = Message::TileKeep {
        layer: 1,
        src: Rect::new(0, 0, 2, 2),
        slot: 0,
    };
    assert!(matches!(
        r.handle(keep.clone()),
        Err(ReceiverError::NotNegotiated(_))
    ));
    let mut r = with_layer(caps::ALL);
    let draw = |slot, dst_x| Message::TileDraw {
        slot,
        layer: 1,
        dst_x,
        dst_y: 0,
    };
    assert!(matches!(
        r.handle(draw(3, 0)),
        Err(ReceiverError::EmptyTile(3))
    ));
    r.handle(keep).unwrap();
    // A tile that would reach past the layer.
    assert!(matches!(
        r.handle(draw(0, 3)),
        Err(ReceiverError::OutOfBounds)
    ));
    // Kept from outside the layer, or from a layer that does not exist.
    let outside = Message::TileKeep {
        layer: 1,
        src: Rect::new(3, 2, 2, 2),
        slot: 1,
    };
    assert!(matches!(r.handle(outside), Err(ReceiverError::OutOfBounds)));
    let unknown = Message::TileKeep {
        layer: 9,
        src: Rect::new(0, 0, 1, 1),
        slot: 1,
    };
    assert!(matches!(
        r.handle(unknown),
        Err(ReceiverError::UnknownLayer(9))
    ));
}

#[test]
fn an_area_is_faded_with_the_same_arithmetic_as_the_sender() {
    let mut r = with_layer(caps::ALL);
    r.handle(Message::LayerBlend {
        layer: 1,
        rect: Rect::new(1, 1, 2, 1),
        alpha: 512,
        beta: [0, 0, -3],
    })
    .unwrap();
    // Pixels 6 and 7: blue doubled, then 3 less.
    assert_eq!(shown(&mut r), [1, 2, 3, 4, 5, 9, 11, 8, 9, 10, 11, 12]);
    let outside = Message::LayerBlend {
        layer: 1,
        rect: Rect::new(3, 0, 2, 1),
        alpha: 256,
        beta: [0; 3],
    };
    assert!(matches!(r.handle(outside), Err(ReceiverError::OutOfBounds)));
    let mut plain = with_layer(caps::ALL & !caps::BLEND);
    let blend = Message::LayerBlend {
        layer: 1,
        rect: Rect::new(0, 0, 1, 1),
        alpha: 256,
        beta: [0; 3],
    };
    assert!(matches!(
        plain.handle(blend),
        Err(ReceiverError::NotNegotiated(_))
    ));
}

#[test]
fn tiles_4k_cap_gates_slots_above_1024() {
    let mut legacy = with_layer(caps::ALL & !caps::TILES_4K);
    let keep_high = Message::TileKeep {
        layer: 1,
        src: Rect::new(0, 0, 2, 2),
        slot: 2048,
    };
    assert!(matches!(
        legacy.handle(keep_high.clone()),
        Err(ReceiverError::LimitExceeded("tile"))
    ));
    let draw_high = Message::TileDraw {
        slot: 2048,
        layer: 1,
        dst_x: 2,
        dst_y: 1,
    };
    assert!(matches!(
        legacy.handle(draw_high.clone()),
        Err(ReceiverError::LimitExceeded("tile"))
    ));

    let mut expanded = with_layer(caps::ALL);
    expanded.handle(keep_high).unwrap();
    expanded
        .handle(Message::LayerUpdate {
            layer: 1,
            rect: Rect::new(0, 0, 2, 2),
            encoding: Encoding::Raw,
            data: raw(&[0; 4]),
        })
        .unwrap();
    expanded.handle(draw_high).unwrap();
    assert_eq!(shown(&mut expanded), [0, 0, 3, 4, 0, 0, 1, 2, 9, 10, 5, 6]);

    let past_4k = Message::TileKeep {
        layer: 1,
        src: Rect::new(0, 0, 2, 2),
        slot: vitral_proto::TILE_SLOTS_4K,
    };
    assert!(matches!(
        expanded.handle(past_4k),
        Err(ReceiverError::LimitExceeded("tile"))
    ));

    // Low-memory receivers automatically decline TILES_4K to stay bounded.
    let low = Limits {
        max_cache_bytes: 4 << 20,
        ..Limits::default()
    };
    let mut small = Receiver::with_caps(low, caps::ALL);
    small.handle(sender_hello(caps::ALL)).unwrap();
    assert_eq!(small.negotiated().unwrap() & caps::TILES_4K, 0);
}
