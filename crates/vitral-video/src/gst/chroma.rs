// SPDX-License-Identifier: AGPL-3.0-only
//! 4:4:4 through GStreamer, where a hardware encoder takes it
//! (`docs/video-444.md`).
//!
//! An element takes 4:4:4 pictures if its sink pad template lists a 4:4:4
//! format of 8 bits. NVIDIA's and VA-API's elements build that template from
//! what the GPU and its driver say: `Y444` where NVENC encodes HEVC 4:4:4,
//! `VUYA` (VA's `AYUV`) where a VA-API driver offers a 4:4:4 encoding
//! profile. The caps after the encoder then ask for the 4:4:4 profile
//! (`main-444`, `high`), which those elements choose by the format they are
//! given. Software encoders take 4:4:4 too, but are never used for it.

use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;
use vitral_proto::Codec;

use super::{software_elements, Encoder};
use crate::{Chroma, EncoderConfig, VideoError};

/// The 4:4:4 formats of 8 bits an encoder may take, the preferred first:
/// planar for NVIDIA's, packed for VA-API's on Intel GPUs.
const FORMATS: [&str; 2] = ["Y444", "VUYA"];

/// The caps after the encoder that ask for `codec`'s 4:4:4 profile; `None`
/// for codecs Vitral codes in 4:2:0 only.
pub(super) fn profile(codec: Codec) -> Option<&'static str> {
    match codec {
        Codec::Av1 => Some("video/x-av1,profile=high"),
        Codec::Hevc => Some("video/x-h265,profile=main-444"),
        Codec::Vp9 | Codec::H264 => None,
    }
}

/// The first 4:4:4 format the element's sink pad template lists, if any,
/// whether the element codes in hardware or not.
pub(super) fn sink_format(element: &str) -> Option<&'static str> {
    let factory = gst::ElementFactory::find(element)?;
    let sinks: Vec<gst::Caps> = factory
        .static_pad_templates()
        .iter()
        .filter(|t| t.direction() == gst::PadDirection::Sink)
        .map(|t| t.caps())
        .collect();
    FORMATS.into_iter().find(|format| {
        let raw = gst::Caps::builder("video/x-raw")
            .field("format", *format)
            .build();
        sinks.iter().any(|caps| caps.can_intersect(&raw))
    })
}

/// The 4:4:4 format to give `element` for `codec`, if it is a hardware
/// encoder that takes one.
pub(super) fn format(element: &str, codec: Codec) -> Option<&'static str> {
    let software = Codec::PREFERENCE
        .into_iter()
        .any(|c| software_elements(c).contains(&element));
    if software || profile(codec).is_none() {
        return None;
    }
    sink_format(element)
}

/// The chroma of the stream that reached `sink`, as the parser before it
/// says it; 4:2:0 if it says nothing.
fn coded(sink: &gst_app::AppSink) -> Chroma {
    let says_444 = sink
        .static_pad("sink")
        .and_then(|pad| pad.current_caps())
        .and_then(|caps| {
            let s = caps.structure(0)?;
            s.get::<&str>("chroma-format").ok().map(|c| c == "4:4:4")
        });
    if says_444 == Some(true) {
        Chroma::Yuv444
    } else {
        Chroma::Yuv420
    }
}

impl Encoder {
    /// `element` started in 4:4:4 with pictures in `format`, once it has
    /// coded a picture that came out as a 4:4:4 stream; `None` if the
    /// pipeline does not link, the caps are refused, or the stream is not
    /// 4:4:4.
    pub(super) fn start_444(
        config: EncoderConfig,
        element: &'static str,
        format: &'static str,
    ) -> Option<Self> {
        let mut encoder = Self::start(config, element, Some(format)).ok()?;
        let black = vec![0u32; config.width as usize * config.height as usize];
        let frames = encoder.push(&black, true, None).ok()?;
        (!frames.is_empty() && coded(&encoder.sink) == Chroma::Yuv444).then_some(encoder)
    }

    /// `element` started in the chroma `config` asks for where it takes it
    /// (`format`, from [`format`]), else in 4:2:0.
    pub(super) fn start_preferring(
        config: EncoderConfig,
        element: &'static str,
        format: Option<&'static str>,
    ) -> Result<Self, VideoError> {
        if config.chroma == Chroma::Yuv444 {
            if let Some(encoder) = format.and_then(|f| Self::start_444(config, element, f)) {
                return Ok(encoder);
            }
        }
        Self::start(config, element, None)
    }

    /// The chroma this encoder codes: 4:4:4 only if asked and its element
    /// took it.
    pub fn chroma(&self) -> Chroma {
        if self.format.is_some() {
            Chroma::Yuv444
        } else {
            Chroma::Yuv420
        }
    }
}

#[cfg(test)]
mod tests;
