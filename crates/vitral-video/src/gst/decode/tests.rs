// SPDX-License-Identifier: AGPL-3.0-only

use gstreamer as gst;
use vitral_proto::{Chroma, Codec};

use super::choice::{candidates, chosen, decodes};
use super::{probe, Decoder};
use crate::VideoError;

fn have(element: &str) -> bool {
    gst::init().is_ok() && gst::ElementFactory::find(element).is_some()
}

#[test]
fn hardware_decoders_are_tried_first() {
    for codec in Codec::PREFERENCE {
        let all = candidates(codec, None);
        let first_software = all.iter().position(|(_, hw)| !hw).expect("software");
        assert!(all[..first_software].iter().all(|(_, hw)| *hw), "{codec:?}");
        assert!(all[first_software..].iter().all(|(_, hw)| !hw), "{codec:?}");
        assert!(
            all.iter().any(|(e, _)| e.starts_with("va")),
            "{codec:?}: VA-API"
        );
        assert!(
            all.iter().any(|(e, _)| e.starts_with("nv")),
            "{codec:?}: NVDEC"
        );
    }
    // A Raspberry Pi's video engine: HEVC (stateless) on a Pi 4 and 5,
    // H.264 (stateful) on a Pi 4.
    assert!(candidates(Codec::Hevc, None).contains(&("v4l2slh265dec", true)));
    assert!(candidates(Codec::H264, None).contains(&("v4l2h264dec", true)));
}

#[test]
fn the_variable_names_one_decoder_or_a_family() {
    assert_eq!(
        candidates(Codec::Hevc, Some("avdec")),
        [("avdec_h265", false)]
    );
    assert_eq!(
        candidates(Codec::Av1, Some(" dav1ddec ")),
        [("dav1ddec", false)]
    );
    let v4l2 = candidates(Codec::H264, Some("v4l2"));
    assert_eq!(v4l2, [("v4l2slh264dec", true), ("v4l2h264dec", true)]);
    assert!(candidates(Codec::Vp9, Some("no-such-decoder")).is_empty());
}

#[test]
fn the_probe_picture_is_told_from_others() {
    let picture = probe::picture();
    assert!(probe::looks_right(&picture));
    assert!(!probe::looks_right(&vec![0; picture.len()]), "black");
    assert!(!probe::looks_right(&picture[1..]), "of another size");
    // A decoder whose chroma comes out swapped, or misread.
    let swapped: Vec<u32> = picture
        .iter()
        .map(|p| (p & 0xff) << 16 | (p & 0xff00) | (p >> 16) & 0xff)
        .collect();
    assert!(!probe::looks_right(&swapped));
    // Some way off, as another colour matrix gives: still right.
    let off: Vec<u32> = picture.iter().map(|p| p.saturating_sub(0x0a0a0a)).collect();
    assert!(probe::looks_right(&off));
}

/// Every probe stream decodes with the system's software decoders, where
/// they are installed, to its picture: the probes are in the form the
/// protocol carries. 4:4:4 ones too, which the processor decodes for this
/// test only. libde265 gives a picture only once the next one comes, which
/// would leave every picture of a layer a frame late: the probe passes it
/// over, so it is not asked here.
#[test]
fn the_probe_streams_decode() {
    let mut ran = 0;
    for codec in Codec::PREFERENCE {
        let software = candidates(codec, None)
            .into_iter()
            .filter(|&(e, hw)| !hw && e != "libde265dec");
        for (element, _) in software {
            if !have(element) || !have(super::stream(codec).1) {
                continue;
            }
            assert!(decodes(element, codec, Chroma::Yuv420), "{element}");
            ran += 1;
            if probe::stream(codec, Chroma::Yuv444).is_some() {
                assert!(decodes(element, codec, Chroma::Yuv444), "{element} 4:4:4");
            }
        }
    }
    eprintln!("{ran} software decoders decode their probe stream");
}

/// A codec decoded by the processor here is offered in 4:2:0 only, and no
/// 4:4:4 layer of it gets a decoder.
#[test]
fn the_processor_never_decodes_444() {
    for codec in [Codec::Av1, Codec::Hevc] {
        let Some(c) = chosen(codec).filter(|c| !c.decoding.hardware) else {
            continue;
        };
        assert!(!c.decoding.yuv444, "{codec:?} by {}", c.element);
        assert!(matches!(
            Decoder::new(codec, Chroma::Yuv444, 64, 64),
            Err(VideoError::Unavailable(_))
        ));
        assert!(Decoder::new(codec, Chroma::Yuv420, 64, 64).is_ok());
    }
}

/// A picture decoded is taken once: by the call that gave its frame, or by
/// a poll after it, not again.
#[test]
fn a_picture_is_taken_once() {
    let Some(c) = chosen(Codec::Vp9).or_else(|| chosen(Codec::Hevc)) else {
        eprintln!("no VP9 or HEVC decoder here; skipped");
        return;
    };
    let codec = if chosen(Codec::Vp9).is_some() {
        Codec::Vp9
    } else {
        Codec::Hevc
    };
    let stream = probe::stream(codec, Chroma::Yuv420).unwrap();
    let mut decoder = Decoder::start(c.element, codec, probe::WIDTH, probe::HEIGHT).unwrap();
    let first = decoder.decode(true, stream).unwrap().map(<[u32]>::to_vec);
    let polled = decoder.poll().unwrap().map(<[u32]>::to_vec);
    match (first, polled) {
        (Some(p), None) | (None, Some(p)) => assert!(probe::looks_right(&p)),
        other => panic!("{other:?}"),
    }
    assert_eq!(decoder.poll().unwrap(), None);
}
