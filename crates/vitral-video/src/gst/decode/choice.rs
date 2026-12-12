// SPDX-License-Identifier: AGPL-3.0-only
//! Which decoder each codec gets. The system's decoders of a codec are
//! tried once, hardware ones first, on the codec's probe stream
//! ([`super::probe`]): the first that decodes it and gives its picture back
//! is chosen. One that is listed but fails, as a GPU's may for a profile it
//! lacks, or whose pictures GStreamer cannot convert, is passed over, so a
//! codec is offered only where a decoder of it works. A hardware decoder
//! that also decodes the 4:4:4 probe stream decodes the codec's 4:4:4
//! layers; the processor never decodes those.

use std::sync::OnceLock;

use gstreamer as gst;
use vitral_proto::{Chroma, Codec};

use super::{probe, stream, Decoder};
use crate::Decoding;

/// Names one decoder to use instead of trying them in turn, such as
/// `avdec_h265`, or a family of them by the start of their names, such as
/// `avdec` for the processor's or `v4l2` for a board's video engine.
const DECODER_VARIABLE: &str = "VITRAL_VIDEO_DECODER";

/// The decoder chosen for a codec, and how it decodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Chosen {
    pub(crate) element: &'static str,
    pub(crate) decoding: Decoding,
}

/// The hardware decoders of `codec`, in the order they are tried: VA-API's
/// (Intel and AMD GPUs), NVIDIA's (NVDEC, under its names of GStreamer 1.22
/// and later, then of before), the kernel's V4L2 ones, stateless then
/// stateful (the video engines of boards: on a Raspberry Pi 4 and 5 HEVC,
/// stateless; on a Pi 4 H.264, stateful), and the older VA-API plugin's.
fn hardware_elements(codec: Codec) -> &'static [&'static str] {
    match codec {
        Codec::H264 => &[
            "vah264dec",
            "nvh264dec",
            "nvh264sldec",
            "v4l2slh264dec",
            "v4l2h264dec",
            "vaapih264dec",
        ],
        Codec::Hevc => &[
            "vah265dec",
            "nvh265dec",
            "nvh265sldec",
            "v4l2slh265dec",
            "v4l2h265dec",
            "vaapih265dec",
        ],
        Codec::Av1 => &["vaav1dec", "nvav1dec", "v4l2slav1dec", "vaapiav1dec"],
        Codec::Vp9 => &[
            "vavp9dec",
            "nvvp9dec",
            "nvvp9sldec",
            "v4l2slvp9dec",
            "v4l2vp9dec",
            "vaapivp9dec",
        ],
    }
}

/// The processor's decoders of `codec`, in the order they are tried.
fn software_elements(codec: Codec) -> &'static [&'static str] {
    match codec {
        Codec::H264 => &["avdec_h264", "openh264dec"],
        Codec::Hevc => &["avdec_h265", "libde265dec"],
        Codec::Av1 => &["dav1ddec", "avdec_av1", "av1dec"],
        Codec::Vp9 => &["vp9dec", "avdec_vp9"],
    }
}

/// The decoders tried for `codec`, in order, each with whether it is a
/// hardware one; only those `only` names, by name or the start of it, if
/// given.
pub(crate) fn candidates(codec: Codec, only: Option<&str>) -> Vec<(&'static str, bool)> {
    let hardware = hardware_elements(codec).iter().map(|&e| (e, true));
    let software = software_elements(codec).iter().map(|&e| (e, false));
    hardware
        .chain(software)
        .filter(|(e, _)| only.is_none_or(|o| e.starts_with(o.trim())))
        .collect()
}

/// The decoder chosen for `codec`, if one decodes it. Every codec's is
/// chosen the first time any is asked for, at once.
pub(crate) fn chosen(codec: Codec) -> Option<Chosen> {
    static CHOSEN: OnceLock<Vec<(Codec, Option<Chosen>)>> = OnceLock::new();
    CHOSEN
        .get_or_init(choose_all)
        .iter()
        .find(|(c, _)| *c == codec)
        .and_then(|(_, chosen)| *chosen)
}

/// Chooses the decoder of every codec, each in a thread of its own, and
/// says in the log which.
fn choose_all() -> Vec<(Codec, Option<Chosen>)> {
    if gst::init().is_err() {
        eprintln!("vitral-video: GStreamer does not start: no video is decoded");
        return Vec::new();
    }
    let only = std::env::var(DECODER_VARIABLE).ok();
    let chosen: Vec<(Codec, Option<Chosen>)> = std::thread::scope(|scope| {
        let tries: Vec<_> = Codec::PREFERENCE
            .into_iter()
            .map(|codec| {
                let only = only.as_deref();
                (codec, scope.spawn(move || choose(codec, only)))
            })
            .collect();
        tries
            .into_iter()
            .map(|(codec, t)| (codec, t.join().ok().flatten()))
            .collect()
    });
    for (codec, c) in &chosen {
        match c {
            Some(c) => eprintln!(
                "vitral-video: {codec:?} video is decoded by {} ({}{})",
                c.element,
                if c.decoding.hardware {
                    "hardware"
                } else {
                    "the processor"
                },
                if c.decoding.yuv444 { ", 4:4:4 too" } else { "" },
            ),
            None => eprintln!("vitral-video: no decoder of {codec:?} video works here"),
        }
    }
    chosen
}

/// The first of `codec`'s decoders that decodes its probe stream.
fn choose(codec: Codec, only: Option<&str>) -> Option<Chosen> {
    gst::ElementFactory::find(stream(codec).1)?;
    candidates(codec, only)
        .into_iter()
        .filter(|(element, _)| gst::ElementFactory::find(element).is_some())
        .find(|&(element, _)| decodes(element, codec, Chroma::Yuv420))
        .map(|(element, hardware)| Chosen {
            element,
            decoding: Decoding {
                hardware,
                yuv444: hardware && decodes(element, codec, Chroma::Yuv444),
            },
        })
}

/// True if `element` decodes `codec`'s probe stream in `chroma` and gives
/// its picture back.
pub(crate) fn decodes(element: &'static str, codec: Codec, chroma: Chroma) -> bool {
    let Some(stream) = probe::stream(codec, chroma) else {
        return false;
    };
    let Ok(mut decoder) = Decoder::start(element, codec, probe::WIDTH, probe::HEIGHT) else {
        return false;
    };
    matches!(decoder.decode(true, stream), Ok(Some(picture)) if probe::looks_right(picture))
}
