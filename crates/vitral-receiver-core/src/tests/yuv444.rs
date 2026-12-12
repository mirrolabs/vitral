// SPDX-License-Identifier: AGPL-3.0-only
//! Video layers in 4:4:4: only where the codec's 4:4:4 bit was negotiated.

use super::*;

fn created(receiver: u32, sender: u32, codec: Codec) -> Result<Option<Event>, ReceiverError> {
    let mut r = Receiver::with_caps(Limits::default(), receiver);
    r.handle(sender_hello(sender)).unwrap();
    r.handle(Message::OutputConfig {
        output: 0,
        width: 4,
        height: 2,
        refresh_mhz: 0,
    })
    .unwrap();
    r.handle(Message::VideoCreate {
        layer: 7,
        output: 0,
        width: 2,
        height: 2,
        codec,
        chroma: Chroma::Yuv444,
    })
}

#[test]
fn a_yuv444_layer_needs_its_bit_on_both_sides() {
    let hevc = caps::VIDEO_HEVC | caps::VIDEO_HEVC_444;
    assert_eq!(
        created(hevc, hevc, Codec::Hevc),
        Ok(Some(Event::VideoCreated {
            layer: 7,
            codec: Codec::Hevc,
            chroma: Chroma::Yuv444,
            width: 2,
            height: 2,
        }))
    );
    let refused = Err(ReceiverError::NotNegotiated("4:4:4 video"));
    // The receiver did not offer it, or the sender did not.
    assert_eq!(created(caps::VIDEO_HEVC, hevc, Codec::Hevc), refused);
    assert_eq!(created(hevc, caps::VIDEO_HEVC, Codec::Hevc), refused);
    // Another codec's 4:4:4 bit does not count.
    let both = hevc | caps::VIDEO_AV1;
    assert_eq!(created(both, both, Codec::Av1), refused);
}
