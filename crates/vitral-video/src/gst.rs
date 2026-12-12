// SPDX-License-Identifier: AGPL-3.0-only
//! Encoding through the system's GStreamer.
//!
//! One pipeline per video layer:
//!
//! ```text
//! appsrc (BGRx) ! videoconvert ! <encoder> ! <parser> ! <stream format> ! appsink
//! ```
//!
//! XRGB8888 in memory, little-endian, is GStreamer's `BGRx`. The encoder is
//! given 4:2:0 pictures of 8 bits ([`PICTURE`]), or in 4:4:4 ([`chroma`])
//! 4:4:4 ones, with caps after it that ask for the 4:4:4 profile. The parser
//! puts the stream in the form the protocol carries, one coded picture per
//! buffer.

use std::time::{Duration, Instant};

use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;
use vitral_proto::Codec;

use crate::{Acceleration, ActiveTiles, CodedFrame, EncoderConfig, VideoError};

mod chroma;
mod decode;
mod input;
mod settings;
mod usable;
pub use decode::Decoder;
use input::Input;
use settings::{set_from_str, settings};
use usable::usable;

/// How long to wait for the coded picture: the encoders are set up to keep
/// no picture back, so it normally comes within milliseconds.
const OUTPUT_WAIT: Duration = Duration::from_millis(200);
/// The first picture also waits for the encoder to start, which takes
/// longer on a slow machine.
const FIRST_OUTPUT_WAIT: Duration = Duration::from_secs(2);

/// The pictures an encoder is given: 4:2:0 of 8 bits, as receivers are
/// told (HEVC and AV1 Main, VP9 profile 0). Without it, an encoder takes
/// the first format it lists: 4:4:4 for x265, which then coded the Range
/// Extensions profile.
const PICTURE: &str = "video/x-raw,format={NV12,I420}";

/// Names one encoder to use instead of trying them in turn, such as
/// `nvh264enc`: to try a given GPU on a machine with two.
const ENCODER_VARIABLE: &str = "VITRAL_VIDEO_ENCODER";

/// The encoders tried for a codec, in order: hardware ones, then software
/// ones. H.264 has no software encoder here, on purpose.
///
/// Hardware encoders: VA-API's, for Intel and AMD GPUs, then NVIDIA's
/// (NVENC, GStreamer's `nvcodec`; NVIDIA GPUs encode no VP9). Some GPUs, such
/// as many Intel ones, encode only through VA-API's low-power entry point,
/// which GStreamer offers as separate `*lpenc` elements. GStreamer names
/// NVIDIA's encoders after the way they take pictures; the older `nvh264enc`
/// is tried last. Boards such as the Raspberry Pi 4 encode H.264 through
/// V4L2 (`v4l2h264enc`, which GStreamer offers only where the device is).
fn encoder_elements(codec: Codec, acceleration: Acceleration) -> Vec<&'static str> {
    let mut elements = encoder_elements_unfiltered(codec);
    if acceleration == Acceleration::AllowSoftware {
        elements.extend_from_slice(software_elements(codec));
    }
    if let Ok(only) = std::env::var(ENCODER_VARIABLE) {
        // One element, or a family of them, such as `nv` for NVIDIA's or
        // `va` for VA-API's.
        elements.retain(|e| e.starts_with(only.trim()));
    }
    elements
}

/// The system's software encoders of `codec`, for `--video software`.
fn software_elements(codec: Codec) -> &'static [&'static str] {
    match codec {
        Codec::Av1 => &["av1enc"],
        // x265, where the system has it: HEVC by the processor.
        Codec::Hevc => &["x265enc"],
        Codec::Vp9 => &["vp9enc"],
        Codec::H264 => &[],
    }
}

/// The hardware encoders of `codec`, the preferred first.
fn encoder_elements_unfiltered(codec: Codec) -> Vec<&'static str> {
    let hardware: &[&str] = match codec {
        Codec::Av1 => &[
            "vaav1enc",
            "vaav1lpenc",
            "nvautogpuav1enc",
            "nvcudaav1enc",
            "nvav1enc",
        ],
        Codec::Hevc => &[
            "vah265enc",
            "vah265lpenc",
            "nvautogpuh265enc",
            "nvcudah265enc",
            "nvh265enc",
        ],
        Codec::Vp9 => &["vavp9enc", "vavp9lpenc"],
        Codec::H264 => &[
            "vah264enc",
            "vah264lpenc",
            "nvautogpuh264enc",
            "nvcudah264enc",
            "nvh264enc",
            // A board's V4L2 memory-to-memory encoder: the Raspberry Pi 4's.
            "v4l2h264enc",
        ],
    };
    hardware.to_vec()
}

/// Every hardware encoder element of this system for which `keep` holds,
/// whatever the codec, the preferred first.
fn hardware_elements(keep: impl Fn(&'static str) -> bool) -> Vec<&'static str> {
    let mut found = Vec::new();
    for codec in Codec::PREFERENCE {
        for element in encoder_elements_unfiltered(codec) {
            if !found.contains(&element) && keep(element) {
                found.push(element);
            }
        }
    }
    found
}

/// True for NVIDIA's encoders.
fn is_nvidia(element: &str) -> bool {
    element.starts_with("nv")
}

/// The parser and stream format after the encoder of `codec`.
fn stream_format(codec: Codec) -> &'static str {
    match codec {
        Codec::Av1 => "av1parse ! video/x-av1,stream-format=obu-stream,alignment=tu",
        Codec::Hevc => {
            "h265parse config-interval=-1 ! video/x-h265,stream-format=byte-stream,alignment=au"
        }
        Codec::Vp9 => "vp9parse ! video/x-vp9,alignment=super-frame",
        Codec::H264 => {
            "h264parse config-interval=-1 ! video/x-h264,stream-format=byte-stream,alignment=au"
        }
    }
}

/// An encoder for one video layer.
pub struct Encoder {
    config: EncoderConfig,
    element: &'static str,
    /// The 4:4:4 format the encoder is given, if it codes 4:4:4.
    format: Option<&'static str>,
    input: Input,
    pipeline: gst::Pipeline,
    src: gst_app::AppSrc,
    sink: gst_app::AppSink,
    pictures: u64,
    /// How long the last picture took to convert and to code.
    split: Option<(Duration, Duration)>,
}

impl Encoder {
    /// The names of this system's hardware encoders that GStreamer can
    /// make, the preferred first.
    pub fn hardware_names() -> Vec<String> {
        if gst::init().is_err() {
            return Vec::new();
        }
        hardware_elements(usable)
            .into_iter()
            .map(String::from)
            .collect()
    }

    /// The names of the hardware encoders GStreamer lists but cannot make
    /// (`gst/usable.rs`): their plugin no longer loads, as NVIDIA's after a driver
    /// update without a restart.
    pub fn broken_names() -> Vec<String> {
        if gst::init().is_err() {
            return Vec::new();
        }
        hardware_elements(usable::broken)
            .into_iter()
            .map(String::from)
            .collect()
    }

    /// True if this system has an encoder for `codec` that GStreamer can
    /// make.
    pub fn available(codec: Codec, acceleration: Acceleration) -> bool {
        gst::init().is_ok()
            && encoder_elements(codec, acceleration)
                .into_iter()
                .any(usable)
    }

    /// True if this system's hardware encoder for `codec`, the first one
    /// [`Self::new`] tries, also codes it in 4:4:4.
    pub fn available_444(codec: Codec) -> bool {
        gst::init().is_ok()
            && encoder_elements(codec, Acceleration::HardwareOnly)
                .into_iter()
                .find(|&e| usable(e))
                .is_some_and(|e| chroma::format(e, codec).is_some())
    }

    /// Starts an encoder, with the first of the system's encoders for the
    /// codec that works: in 4:4:4 if asked and it takes it, else in 4:2:0.
    /// An element GStreamer cannot make is skipped without being tried in
    /// a pipeline (`gst/usable.rs`).
    pub fn new(config: EncoderConfig) -> Result<Self, VideoError> {
        let EncoderConfig { width, height, .. } = config;
        if width == 0 || height == 0 || width % 2 != 0 || height % 2 != 0 {
            return Err(VideoError::InvalidSize);
        }
        gst::init().map_err(|e| VideoError::Codec(e.to_string()))?;
        let mut last_error = VideoError::Unavailable(config.codec);
        for element in encoder_elements(config.codec, config.acceleration) {
            if !usable(element) {
                continue;
            }
            let format = chroma::format(element, config.codec);
            match Self::start_preferring(config, element, format) {
                Ok(encoder) => return Ok(encoder),
                Err(e) => last_error = e,
            }
        }
        Err(last_error)
    }

    /// Starts `element`, in 4:4:4 if given a 4:4:4 `format`.
    fn start(
        config: EncoderConfig,
        element: &'static str,
        format: Option<&'static str>,
    ) -> Result<Self, VideoError> {
        let codec_error = |e: &dyn std::fmt::Display| VideoError::Codec(format!("{element}: {e}"));
        let (format_444, profile) = match (format, chroma::profile(config.codec)) {
            (Some(f), Some(p)) => (Some(f), format!("{p} ! ")),
            _ => (None, settings::caps_after(element).to_owned()),
        };
        let input = Input::for_encoder(&config, element, format_444);
        let description = input.pipeline(
            &config,
            element,
            format_444,
            &profile,
            stream_format(config.codec),
        );
        let pipeline = gst::parse::launch(&description)
            .inspect_err(|_| usable::failed(element))
            .map_err(|e| codec_error(&e))?
            .downcast::<gst::Pipeline>()
            .map_err(|_| codec_error(&"not a pipeline"))?;
        let by_name = |name: &str| {
            pipeline
                .by_name(name)
                .ok_or_else(|| codec_error(&format!("no element {name}")))
        };
        let encoder = by_name("enc")?;
        let mut set: Vec<&str> = Vec::new();
        for (property, value) in settings(element, &config) {
            if !set.contains(&property) && set_from_str(&encoder, property, &value) {
                set.push(property);
            }
        }
        // Where fallback `videoconvert` is in use, run it on several threads.
        if let Some(convert) = pipeline.by_name("convert") {
            let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
            let threads = settings::convert_threads(cores).to_string();
            set_from_str(&convert, "n-threads", &threads);
        }
        let src = by_name("src")?
            .downcast::<gst_app::AppSrc>()
            .map_err(|_| codec_error(&"src is not an appsrc"))?;
        let sink = by_name("sink")?
            .downcast::<gst_app::AppSink>()
            .map_err(|_| codec_error(&"sink is not an appsink"))?;
        pipeline
            .set_state(gst::State::Playing)
            .map_err(|e| codec_error(&e))?;
        Ok(Self {
            config,
            element,
            format: format.filter(|_| !profile.is_empty()),
            input,
            pipeline,
            src,
            sink,
            pictures: 0,
            split: None,
        })
    }

    /// Sets the bit rate of the running encoder, where its element takes a
    /// new one while it codes (`gst/settings.rs`). An error
    /// means it does not: a new encoder is made instead.
    pub fn set_bitrate(&mut self, bitrate: u32) -> Result<(), VideoError> {
        let config = EncoderConfig {
            bitrate,
            ..self.config
        };
        let live = self
            .pipeline
            .by_name("enc")
            .is_some_and(|enc| settings::set_live_bitrate(self.element, &enc, &config));
        if !live {
            return Err(self.failure(&"the bit rate is set when the encoder starts"));
        }
        self.config = config;
        Ok(())
    }

    /// How long the last picture took to convert and to code, where the
    /// encoder says it.
    pub fn split(&self) -> Option<(Duration, Duration)> {
        self.split
    }

    /// The system encoder in use, for logs.
    pub fn element(&self) -> &str {
        self.element
    }

    pub fn config(&self) -> &EncoderConfig {
        &self.config
    }

    /// Encodes one picture, XRGB8888 of the configured size, as a key frame
    /// if asked. Returns the coded pictures ready: normally this one.
    pub fn encode(
        &mut self,
        pixels: &[u32],
        keyframe: bool,
    ) -> Result<Vec<CodedFrame>, VideoError> {
        self.encode_masked(pixels, keyframe, None)
    }

    /// Encodes one picture, converting only active tiles into NV12 on delta
    /// frames when direct NV12 input is active.
    pub fn encode_masked(
        &mut self,
        pixels: &[u32],
        keyframe: bool,
        active: Option<ActiveTiles<'_>>,
    ) -> Result<Vec<CodedFrame>, VideoError> {
        let expected = self.config.width as usize * self.config.height as usize;
        if pixels.len() != expected {
            return Err(VideoError::WrongPictureSize);
        }
        let frames = self.push(pixels, keyframe, active)?;
        if !keyframe || frames.iter().any(|f| f.keyframe) {
            return Ok(frames);
        }
        // Some encoders ignore the request for a key frame. A new encoder
        // starts with one; the pictures coded so far are not needed.
        *self = Self::start(self.config, self.element, self.format)?;
        self.push(pixels, true, None)
    }

    /// Hands one picture to the encoder and collects what it gives back.
    fn push(
        &mut self,
        pixels: &[u32],
        keyframe: bool,
        active: Option<ActiveTiles<'_>>,
    ) -> Result<Vec<CodedFrame>, VideoError> {
        let t_conv = Instant::now();
        let buffer = self
            .input
            .buffer(&self.config, self.pictures, pixels, keyframe, active)
            .map_err(|e| self.failure(&e))?;
        let convert = t_conv.elapsed();
        let t_code = Instant::now();
        if keyframe || self.pictures == 0 {
            let event = gstreamer_video::DownstreamForceKeyUnitEvent::builder()
                .all_headers(true)
                .build();
            self.src.send_event(event);
        }
        self.pictures += 1;
        self.src.push_buffer(buffer).map_err(|e| self.failure(&e))?;
        let mut frames = Vec::new();
        let mut wait = if self.pictures == 1 {
            FIRST_OUTPUT_WAIT
        } else {
            OUTPUT_WAIT
        };
        while let Some(sample) = self
            .sink
            .try_pull_sample(gst::ClockTime::try_from(wait).ok())
        {
            frames.push(coded_frame(&sample).ok_or_else(|| self.failure(&"empty sample"))?);
            wait = Duration::ZERO;
        }
        self.split = Some((convert, t_code.elapsed()));
        if frames.is_empty() {
            self.check_bus()?;
        }
        Ok(frames)
    }

    /// The error the pipeline reported, if any.
    fn check_bus(&self) -> Result<(), VideoError> {
        let Some(bus) = self.pipeline.bus() else {
            return Ok(());
        };
        match bus.pop_filtered(&[gst::MessageType::Error]) {
            Some(msg) => match msg.view() {
                gst::MessageView::Error(e) => Err(self.failure(&e.error())),
                _ => Ok(()),
            },
            None => Ok(()),
        }
    }

    fn failure(&self, e: &dyn std::fmt::Display) -> VideoError {
        VideoError::Codec(format!("{}: {e}", self.element))
    }
}

/// A coded picture from the encoder: a key frame unless GStreamer marks it
/// as depending on earlier pictures.
fn coded_frame(sample: &gst::Sample) -> Option<CodedFrame> {
    let buffer = sample.buffer()?;
    let map = buffer.map_readable().ok()?;
    if map.is_empty() {
        return None;
    }
    Some(CodedFrame {
        keyframe: !buffer.flags().contains(gst::BufferFlags::DELTA_UNIT),
        data: map.to_vec(),
    })
}

impl Drop for Encoder {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

#[cfg(test)]
mod settings_tests {
    use super::*;

    #[test]
    fn gpu_encoders_come_first_with_settings_of_their_own() {
        let h264 = encoder_elements(Codec::H264, Acceleration::AllowSoftware);
        assert_eq!(h264[..2], ["vah264enc", "vah264lpenc"]);
        assert!(h264.contains(&"nvh264enc"), "NVIDIA's encoders are tried");
        let vp9 = encoder_elements(Codec::Vp9, Acceleration::HardwareOnly);
        assert!(
            !vp9.iter().any(|e| is_nvidia(e)),
            "NVIDIA GPUs encode no VP9"
        );
        assert!(
            !vp9.contains(&"vp9enc"),
            "no software encoder unless allowed"
        );
        // NVIDIA's encoders get low-latency settings of their own.
        let config = EncoderConfig::new(Codec::H264, 640, 480, 30, Acceleration::HardwareOnly);
        let nv = settings("nvh264enc", &config);
        assert!(nv.contains(&("zerolatency", "true".into())));
        assert!(nv.contains(&("bframes", "0".into())));
    }
}
