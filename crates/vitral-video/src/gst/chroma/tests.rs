// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of the 4:4:4 pipeline. No GPU is needed: the software encoders,
//! which are never used for 4:4:4 otherwise, stand in for the hardware ones
//! to check the pipeline, and an element without 4:4:4 for one that refuses.

use super::*;
use crate::{Acceleration, CodedFrame};

fn config(codec: Codec) -> EncoderConfig {
    EncoderConfig::new(codec, 96, 64, 30, Acceleration::AllowSoftware).with_chroma(Chroma::Yuv444)
}

/// True if this system has `element`; says so when it does not.
fn have(element: &str) -> bool {
    gst::init().unwrap();
    let found = gst::ElementFactory::find(element).is_some();
    if !found {
        eprintln!("no {element} here; skipped");
    }
    found
}

/// A few pictures coded, the first a key frame.
fn coded(encoder: &mut Encoder) -> Vec<CodedFrame> {
    let picture: Vec<u32> = (0..96 * 64u32)
        .map(|i| i.wrapping_mul(2_654_435_761) >> 8)
        .collect();
    (0..4)
        .flat_map(|t| encoder.encode(&picture, t == 0).unwrap())
        .collect()
}

#[test]
fn only_hevc_and_av1_have_a_444_profile() {
    assert!(profile(Codec::Hevc).is_some_and(|p| p.contains("main-444")));
    assert!(profile(Codec::Av1).is_some_and(|p| p.contains("high")));
    assert_eq!(profile(Codec::Vp9), None);
    assert_eq!(profile(Codec::H264), None);
}

#[test]
fn software_encoders_are_never_used_for_444() {
    for (element, codec) in [("x265enc", Codec::Hevc), ("av1enc", Codec::Av1)] {
        if !have(element) {
            continue;
        }
        // They take 4:4:4 pictures, but only a hardware encoder may.
        assert_eq!(sink_format(element), Some("Y444"), "{element}");
        assert_eq!(format(element, codec), None, "{element}");
    }
    // And with only software encoders, a 4:4:4 layer is coded in 4:2:0.
    if have("x265enc") && !Encoder::available(Codec::Hevc, Acceleration::HardwareOnly) {
        let encoder = Encoder::new(config(Codec::Hevc)).unwrap();
        assert_eq!(encoder.element(), "x265enc");
        assert_eq!(encoder.chroma(), Chroma::Yuv420);
        assert!(!Encoder::available_444(Codec::Hevc));
    }
}

#[test]
fn the_444_pipeline_codes_a_444_stream() {
    for (element, codec) in [("x265enc", Codec::Hevc), ("av1enc", Codec::Av1)] {
        if !have(element) {
            continue;
        }
        let mut encoder = Encoder::start_444(config(codec), element, "Y444")
            .unwrap_or_else(|| panic!("{element} in 4:4:4"));
        assert_eq!(encoder.chroma(), Chroma::Yuv444);
        let frames = coded(&mut encoder);
        assert!(frames.first().is_some_and(|f| f.keyframe), "{element}");
        assert_eq!(super::coded(&encoder.sink), Chroma::Yuv444, "{element}");
    }
}

#[test]
fn an_element_that_refuses_444_falls_back_to_420() {
    // x265enc takes no packed 4:4:4 pictures: the pipeline does not link.
    if have("x265enc") {
        assert!(Encoder::start_444(config(Codec::Hevc), "x265enc", "VUYA").is_none());
        let mut encoder =
            Encoder::start_preferring(config(Codec::Hevc), "x265enc", Some("VUYA")).unwrap();
        assert_eq!(encoder.chroma(), Chroma::Yuv420);
        assert!(!coded(&mut encoder).is_empty());
        assert_eq!(super::coded(&encoder.sink), Chroma::Yuv420);
    }
    // SVT-AV1 takes 4:2:0 pictures only.
    if have("svtav1enc") {
        assert_eq!(sink_format("svtav1enc"), None);
        assert!(Encoder::start_444(config(Codec::Av1), "svtav1enc", "Y444").is_none());
    }
}

#[test]
fn hardware_444_is_offered_only_where_the_encoder_takes_it() {
    gst::init().unwrap();
    for codec in Codec::PREFERENCE {
        let first = super::super::encoder_elements(codec, Acceleration::HardwareOnly)
            .into_iter()
            .find(|e| gst::ElementFactory::find(e).is_some());
        let takes = first.is_some_and(|e| format(e, codec).is_some());
        assert_eq!(Encoder::available_444(codec), takes, "{codec:?}");
        if first.is_none() {
            // No GPU encoder, as in a container: never 4:4:4.
            assert!(!Encoder::available_444(codec));
        }
    }
    assert_eq!(
        crate::encoder_caps_444() & !vitral_proto::caps::VIDEO_444,
        0
    );
}
