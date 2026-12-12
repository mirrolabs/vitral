// SPDX-License-Identifier: AGPL-3.0-only
//! Video encoding and decoding for Vitral's video layers, through the platform's codecs.
//!
//! Vitral contains no video codec of its own. On Linux this crate drives the
//! system's GStreamer; on Windows, Media Foundation. Elsewhere, or on Linux
//! without GStreamer, no encoder is available. Senders encode with
//! [`Encoder`]; the native receiver decodes with [`Decoder`]. A browser
//! decodes with its own decoders.
//!
//! Encoders, in order of preference:
//!
//! 1. hardware encoders: VA-API, NVIDIA's, a board's V4L2 H.264 encoder (such
//!    as the Raspberry Pi 4's) on Linux; the system's hardware AV1, HEVC and
//!    H.264 encoders on Windows;
//! 2. with [`Acceleration::AllowSoftware`] only, where no hardware encoder
//!    exists: the system's software AV1, HEVC (x265) and VP9 encoders on
//!    Linux, and Windows' own H.264 encoder. Linux never uses a software H.264
//!    encoder.
//!
//! Pictures are XRGB8888, row-major, as everywhere in Vitral. Coded frames
//! come out in the form the protocol carries (spec §5.14): an AV1 temporal
//! unit, a VP9 frame or superframe, or an H.264 or HEVC Annex B access unit.
//! They are 4:2:0, or 4:4:4 where asked and a hardware encoder supports it
//! ([`encoder_caps_444`], `docs/video-444.md`).
//!
//! For decoding on Linux, each codec gets the first GStreamer decoder that
//! decodes a probe stream of it, hardware decoders (VA-API, NVDEC, a board's
//! V4L2 video engine) before software ones. On Windows, Media Foundation
//! decodes. The receiver offers the codecs that [`decoder_caps`] returns: the
//! ones decoded in hardware, where there are any.

use std::fmt;

pub use offer::{decoder_caps, Decoding};
pub use vitral_proto::Chroma;
use vitral_proto::{caps, Codec};

#[cfg(all(target_os = "linux", feature = "gstreamer"))]
mod gst;
#[cfg(all(target_os = "linux", feature = "gstreamer"))]
pub use gst::{Decoder, Encoder};

#[cfg(windows)]
mod mf;
#[cfg_attr(not(all(target_os = "linux", feature = "gstreamer")), allow(dead_code))]
mod nv12;
mod offer;
mod tried;
#[cfg(windows)]
pub use mf::{Decoder, Encoder};

#[cfg(not(any(all(target_os = "linux", feature = "gstreamer"), windows)))]
mod none;
#[cfg(not(any(all(target_os = "linux", feature = "gstreamer"), windows)))]
pub use none::{Decoder, Encoder};

/// Active square tiles of a masked video layer: only tiles marked `true` need
/// to be converted into the encoder's NV12 input on delta frames, leaving
/// inactive tiles unchanged so the encoder emits skip blocks outside them.
#[derive(Clone, Copy)]
pub struct ActiveTiles<'a> {
    pub tile: u32,
    pub columns: u32,
    pub rows: u32,
    pub shown: &'a [bool],
}

/// Which encoders may be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acceleration {
    /// Hardware encoders only: encoding costs the processor almost nothing.
    HardwareOnly,
    /// Hardware encoders first, then the software AV1 and VP9 encoders.
    AllowSoftware,
}

/// The names of this system's hardware video encoders, the preferred first:
/// what `VITRAL_VIDEO_ENCODER` may name.
pub fn hardware_encoders() -> Vec<String> {
    Encoder::hardware_names()
}

/// The names of the hardware video encoders this system lists but cannot
/// make, such as NVIDIA's after its driver was updated without a restart:
/// none of them is offered or tried.
pub fn broken_hardware_encoders() -> Vec<String> {
    Encoder::broken_names()
}

/// The capability bits of the codecs that have an encoder here, for
/// `EngineConfig::video`: those of the hardware encoders where there are
/// any, else, where allowed, those of the software ones. A link takes the
/// codec both ends have that spends the fewest bits (AV1, HEVC, VP9, then
/// H.264), so a software encoder offered beside a hardware one would be
/// taken before it, at the processor's cost.
pub fn encoder_caps(acceleration: Acceleration) -> u32 {
    let offered = |acceleration| {
        Codec::PREFERENCE
            .into_iter()
            .filter(|&codec| Encoder::available(codec, acceleration))
            .fold(0, |bits, codec| bits | codec.cap())
            & caps::VIDEO
    };
    let hardware = offered(Acceleration::HardwareOnly);
    if hardware != 0 {
        hardware
    } else {
        offered(acceleration)
    }
}

/// The 4:4:4 capability bits of the codecs whose hardware encoder, the
/// one used for them in 4:2:0, also codes 4:4:4: never a software encoder,
/// another GPU, or the processor. Offered with [`encoder_caps`]' codecs.
pub fn encoder_caps_444() -> u32 {
    Codec::PREFERENCE
        .into_iter()
        .filter(|&codec| Encoder::available_444(codec))
        .fold(0, |bits, codec| bits | codec.cap_444())
}

/// The rate buffer, in pictures, encoders are made with: a tenth of a
/// second at 60 pictures a second.
pub const BUFFER_PICTURES: u32 = 6;

/// What an encoder is asked to produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncoderConfig {
    pub codec: Codec,
    /// Picture size; both even.
    pub width: u32,
    pub height: u32,
    /// Pictures per second the encoder plans its bit rate for.
    pub fps: u32,
    /// Target bit rate, in bits per second.
    pub bitrate: u32,
    pub acceleration: Acceleration,
    /// The rate buffer, in pictures, where the encoder takes it (Media
    /// Foundation's): how much larger than the others a picture may be. A
    /// menu opening or a page shown changes much of the screen in one
    /// picture, which a small buffer starves into blocks; the bit rate over
    /// a second stays the same.
    pub buffer_pictures: u32,
    /// The chroma asked for. An encoder that cannot code 4:4:4 codes 4:2:0
    /// instead, and says so ([`Encoder::chroma`]).
    pub chroma: Chroma,
}

impl EncoderConfig {
    /// A configuration with a bit rate suited to the size and refresh rate
    /// over Wi-Fi: scales sublinearly above 30 pictures per second (since
    /// inter-frame changes shrink as frame rate grows) and stays within a
    /// wireless-friendly ceiling. A screen's text needs more than a film's
    /// faces: at two thirds of this, text scrolled on a tablet blurred
    /// while it moved. A crowded link lowers it.
    pub fn new(
        codec: Codec,
        width: u32,
        height: u32,
        fps: u32,
        acceleration: Acceleration,
    ) -> Self {
        let fps = fps.max(1);
        let effective_fps = if fps <= 30 { fps } else { 30 + (fps - 30) / 4 };
        // What H.264 needs for the picture; newer codecs reach the same
        // quality with a share of it.
        let h264 = u64::from(width) * u64::from(height) * u64::from(effective_fps) * 3 / 16;
        let bitrate = (h264 * bitrate_percent(codec) / 100).clamp(200_000, 30_000_000) as u32;
        Self {
            codec,
            width,
            height,
            fps,
            bitrate,
            acceleration,
            buffer_pictures: BUFFER_PICTURES,
            chroma: Chroma::Yuv420,
        }
    }

    /// The same, asking for `chroma`, at the same bit rate.
    pub fn with_chroma(self, chroma: Chroma) -> Self {
        Self { chroma, ..self }
    }

    /// The same, with a rate buffer of `pictures` pictures.
    pub fn with_buffer(self, pictures: u32) -> Self {
        Self {
            buffer_pictures: pictures.max(1),
            ..self
        }
    }
}

/// The share of H.264's bit rate, in percent, a layer of `codec` takes.
/// HEVC and AV1 reach H.264's quality with about a third fewer bits; they
/// keep part of that saving for better pictures than H.264's, and send
/// about a quarter fewer bytes.
fn bitrate_percent(codec: Codec) -> u64 {
    match codec {
        Codec::H264 => 100,
        Codec::Vp9 => 85,
        Codec::Hevc => 75,
        Codec::Av1 => 70,
    }
}

/// One coded picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodedFrame {
    /// A picture the decoder can start from.
    pub keyframe: bool,
    pub data: Vec<u8>,
}

#[derive(Debug)]
pub enum VideoError {
    /// No encoder for this codec on this system.
    Unavailable(Codec),
    /// The size is not even, or zero.
    InvalidSize,
    /// The picture does not have the configured size.
    WrongPictureSize,
    /// The platform's codec failed.
    Codec(String),
}

impl fmt::Display for VideoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VideoError::Unavailable(codec) => write!(f, "no {codec:?} codec on this system"),
            VideoError::InvalidSize => f.write_str("video sizes must be even and not zero"),
            VideoError::WrongPictureSize => {
                f.write_str("the picture does not have the video's size")
            }
            VideoError::Codec(e) => write!(f, "video codec: {e}"),
        }
    }
}

impl std::error::Error for VideoError {}

#[cfg(test)]
mod tests;
