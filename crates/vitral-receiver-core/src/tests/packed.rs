// SPDX-License-Identifier: AGPL-3.0-only
//! Packed updates: each form only with the features it needs.

use super::*;

/// The result of a packed update of `data` on a link that negotiated
/// `caps_`, to a 2 by 2 layer.
fn update(caps_: u32, data: Vec<u8>) -> Result<Option<Event>, ReceiverError> {
    let mut r = Receiver::default();
    r.handle(sender_hello(caps_)).unwrap();
    r.handle(Message::OutputConfig {
        output: 0,
        width: 2,
        height: 2,
        refresh_mhz: 60_000,
    })
    .unwrap();
    r.handle(Message::LayerCreate {
        layer: 1,
        output: 0,
        width: 2,
        height: 2,
    })
    .unwrap();
    r.handle(Message::LayerUpdate {
        layer: 1,
        rect: Rect::new(0, 0, 2, 2),
        encoding: Encoding::Packed,
        data,
    })
}

#[test]
fn the_zstandard_forms_need_their_features() {
    let refused = |r: Result<_, _>| matches!(r, Err(ReceiverError::NotNegotiated(_)));
    // A solid colour needs only `PACKED`.
    let solid = vec![0, 0xff, 1, 2, 3];
    assert!(update(caps::PACKED | caps::LZ4, solid.clone()).is_ok());
    assert!(refused(update(caps::ALL & !caps::PACKED, solid)));
    // Form 4 needs `ZSTD`; form 5 needs `ZSTD_DICT` too.
    let frame = |form: u8| vec![form, 0xff, 12, 0, 0, 0, 0x28, 0xb5, 0x2f, 0xfd];
    assert!(refused(update(caps::ALL & !caps::ZSTD, frame(4))));
    assert!(refused(update(caps::ALL & !caps::ZSTD_DICT, frame(5))));
    // With them, the same bytes get as far as decoding, and fail there.
    assert!(!refused(update(caps::ALL, frame(4))));
    assert!(!refused(update(caps::ALL, frame(5))));
}
