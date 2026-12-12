// SPDX-License-Identifier: AGPL-3.0-only
//! The settings each encoder element is given.

use gstreamer as gst;
use gstreamer::glib;
use gstreamer::prelude::*;

use super::is_nvidia;
use crate::EncoderConfig;

/// How far above its mean a layer's bit rate may rise for a moment, in
/// percent, where the encoder takes a variable rate.
const PEAK_PERCENT: u32 = 125;

/// The caps right after `element`, ending in ` ! `, where it needs them: the
/// Raspberry Pi's V4L2 encoder negotiates nothing until told an H.264 level,
/// and 4.2 holds 1920x1080 at 60 pictures a second, the most it codes.
pub(super) fn caps_after(element: &str) -> &'static str {
    match element {
        "v4l2h264enc" => "video/x-h264,level=(string)4.2 ! ",
        _ => "",
    }
}

/// The threads `videoconvert` converts a picture with, on a processor of
/// `cores` cores: half of them, four at most, at least one. On one thread,
/// converting a phone's 2352 by 1088 screen to NV12 took 14 to 30 ms a
/// picture, as long as a frame at 60 a second.
pub(super) fn convert_threads(cores: usize) -> usize {
    (cores / 2).clamp(1, 4)
}

/// The threads a software encoder codes with, on a processor of `cores`
/// cores: up to eight; on an ARM board, such as a Raspberry Pi, half of
/// them, the others left to the desktop being sent and the video playing
/// in it. Pictures then come more slowly, never the desktop.
pub(super) fn software_threads(cores: usize, arch: &str) -> usize {
    match arch {
        "aarch64" | "arm" => (cores / 2).max(1),
        _ => cores.clamp(1, 8),
    }
}

/// Settings for low latency, as `(property, value)`: no picture held back,
/// a rate buffer of one second, as for video calls, and on NVIDIA's
/// encoders and x265 a bit rate that may rise to [`PEAK_PERCENT`] of
/// its mean for a moment: a picture where much changes gets the bits to be
/// sharp at once, one where little changes takes few. Properties an encoder does not have, or values it does not take,
/// are skipped; a property listed twice is set to the first value taken.
pub(super) fn settings(element: &str, config: &EncoderConfig) -> Vec<(&'static str, String)> {
    let kbps = (config.bitrate / 1000).to_string();
    let peak_kbps = u64::from(config.bitrate) * u64::from(PEAK_PERCENT) / 100 / 1000;
    // A key frame a minute at most: receivers ask for one when they need it.
    let key_interval = (config.fps.max(1) * 60).to_string();
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    let threads = software_threads(cores, std::env::consts::ARCH).to_string();
    match element {
        "vp9enc" => vec![
            ("deadline", "1".into()),
            ("cpu-used", "8".into()),
            ("lag-in-frames", "0".into()),
            ("end-usage", "cbr".into()),
            // In bits per second, unlike the others.
            ("target-bitrate", config.bitrate.to_string()),
            ("keyframe-max-dist", key_interval),
            ("threads", threads),
            ("row-mt", "true".into()),
            ("buffer-size", "1000".into()),
            ("buffer-initial-size", "500".into()),
            ("buffer-optimal-size", "600".into()),
        ],
        "av1enc" => vec![
            ("usage-profile", "realtime".into()),
            ("cpu-used", "10".into()),
            ("lag-in-frames", "0".into()),
            ("end-usage", "cbr".into()),
            ("target-bitrate", kbps),
            // GStreamer's default allows no quantizer above 0, which defeats
            // the bit rate.
            ("min-quantizer", "0".into()),
            ("max-quantizer", "63".into()),
            ("keyframe-max-dist", key_interval),
            ("threads", threads),
            ("row-mt", "true".into()),
            ("buf-sz", "1000".into()),
            ("buf-initial-sz", "500".into()),
            ("buf-optimal-sz", "600".into()),
        ],
        // x265 for low latency: no picture looked ahead at or reordered, the
        // fastest presets that keep pictures sharp.
        "x265enc" => vec![
            ("tune", "zerolatency".into()),
            ("speed-preset", "superfast".into()),
            ("bitrate", kbps),
            ("key-int-max", key_interval),
            (
                "option-string",
                format!(
                    "bframes=0:rc-lookahead=0:pools={threads}:vbv-bufsize={}:vbv-maxrate={peak_kbps}",
                    config.bitrate / 1000,
                ),
            ),
        ],
        // NVIDIA's encoders, older and newer: the lowest-latency preset and
        // tuning, no picture reordered or looked ahead at.
        e if is_nvidia(e) => vec![
            ("preset", "p1".into()),
            ("preset", "low-latency-hp".into()),
            ("tune", "ultra-low-latency".into()),
            ("multi-pass", "disabled".into()),
            ("rate-control", "vbr".into()),
            ("rate-control", "cbr".into()),
            ("rc-mode", "vbr".into()),
            ("rc-mode", "cbr".into()),
            ("bitrate", kbps.clone()),
            ("max-bitrate", peak_kbps.to_string()),
            ("vbv-buffer-size", kbps),
            ("gop-size", key_interval),
            ("b-frames", "0".into()),
            ("bframes", "0".into()),
            ("zero-reorder-delay", "true".into()),
            ("zerolatency", "true".into()),
            ("rc-lookahead", "0".into()),
        ],
        // A V4L2 encoder (the Raspberry Pi 4's) takes its settings as V4L2
        // controls: a constant bit rate in bits per second, a key frame a
        // minute at most, the parameter sets with each.
        "v4l2h264enc" => vec![(
            "extra-controls",
            format!(
                "controls,video_bitrate={},video_bitrate_mode=1,h264_i_frame_period={key_interval},\
                 repeat_sequence_header=1",
                config.bitrate
            ),
        )],
        // VA-API encoders. Which rate controls a VA-API encoder offers
        // depends on the GPU (some low-power ones lack a constant bit
        // rate): the first one it takes is kept.
        _ => vec![
            ("target-usage", "7".into()),
            ("rate-control", "cbr".into()),
            ("rate-control", "vbr".into()),
            ("bitrate", kbps),
            ("key-int-max", key_interval),
            ("ref-frames", "1".into()),
            ("b-frames", "0".into()),
        ],
    }
}

/// The settings that carry an encoder's bit rate.
const BITRATE: [&str; 3] = ["bitrate", "target-bitrate", "max-bitrate"];

/// Sets the bit rate of `config` on `element`, a running encoder of the
/// element named `name`, if every property of its settings that carries the
/// bit rate takes a new value while it codes (`GST_PARAM_MUTABLE_PLAYING`,
/// as x265's `bitrate`). False, and nothing set, if any does not: a new
/// encoder of the same size, the only other way, restarts the stream.
pub(super) fn set_live_bitrate(name: &str, element: &gst::Element, config: &EncoderConfig) -> bool {
    let mut rates: Vec<(&str, String)> = settings(name, config)
        .into_iter()
        .filter(|(property, _)| BITRATE.contains(property))
        .filter(|(property, _)| element.find_property(property).is_some())
        .collect();
    // A property listed twice takes its first value, as at the start.
    rates.dedup_by(|b, a| a.0 == b.0);
    let live = |property: &str| {
        element
            .find_property(property)
            .is_some_and(|spec| spec.flags().contains(gst::PARAM_FLAG_MUTABLE_PLAYING))
    };
    if rates.is_empty() || !rates.iter().all(|(property, _)| live(property)) {
        return false;
    }
    rates
        .iter()
        .all(|(property, value)| set_from_str(element, property, value))
}

/// Sets `property` of `element` from text, if it has a writable property of
/// that name that takes `value`; a number outside the property's range is
/// brought within it. Unlike GStreamer's own helpers, it never panics: which
/// values an encoder takes depends on the system.
pub(super) fn set_from_str(element: &gst::Element, property: &str, value: &str) -> bool {
    let Some(spec) = element.find_property(property) else {
        return false;
    };
    if !spec.flags().contains(glib::ParamFlags::WRITABLE) {
        return false;
    }
    let Ok(value) = glib::Value::deserialize(value, spec.value_type()) else {
        return false;
    };
    let Some(value) = within_range(&spec, value) else {
        return false;
    };
    element.set_property_from_value(property, &value);
    true
}

/// `value` brought within the range of the numeric property `spec`; other
/// values as they are. `None` if it is not of the property's type.
fn within_range(spec: &glib::ParamSpec, value: glib::Value) -> Option<glib::Value> {
    macro_rules! clamp {
        ($spec:ty, $t:ty) => {
            if let Some(s) = spec.downcast_ref::<$spec>() {
                let v = value.get::<$t>().ok()?;
                return Some(v.clamp(s.minimum(), s.maximum()).to_value());
            }
        };
    }
    clamp!(glib::ParamSpecUInt, u32);
    clamp!(glib::ParamSpecInt, i32);
    clamp!(glib::ParamSpecUInt64, u64);
    clamp!(glib::ParamSpecInt64, i64);
    clamp!(glib::ParamSpecDouble, f64);
    Some(value)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use gstreamer as gst;
    use gstreamer::glib;
    use gstreamer::prelude::*;
    use vitral_proto::Codec;

    use super::{
        caps_after, convert_threads, set_from_str, settings, software_threads, within_range,
    };
    use crate::gst::encoder_elements;
    use crate::{Acceleration, EncoderConfig};

    #[test]
    fn a_boards_v4l2_encoder_is_tried_for_h264_with_controls_it_takes() {
        let h264 = encoder_elements(Codec::H264, Acceleration::HardwareOnly);
        assert!(h264.contains(&"v4l2h264enc"));
        let config = EncoderConfig::new(Codec::H264, 1280, 720, 30, Acceleration::HardwareOnly);
        let set = settings("v4l2h264enc", &config);
        let [(property, controls)] = set.as_slice() else {
            panic!("one setting expected: {set:?}");
        };
        assert_eq!(*property, "extra-controls");
        gst::init().unwrap();
        let controls = gst::Structure::from_str(controls).unwrap();
        let bitrate = controls.get::<i32>("video_bitrate").unwrap();
        assert_eq!(bitrate as u32, config.bitrate);
        assert_eq!(controls.get::<i32>("h264_i_frame_period"), Ok(1800));
        let level = caps_after("v4l2h264enc").trim_end_matches(" ! ");
        assert!(gst::Caps::from_str(level).is_ok());
        assert_eq!(caps_after("vah264enc"), "");
    }

    #[test]
    fn conversion_takes_half_the_cores_up_to_four() {
        assert_eq!(convert_threads(1), 1);
        assert_eq!(convert_threads(2), 1);
        assert_eq!(convert_threads(4), 2);
        assert_eq!(convert_threads(16), 4);
        // The system's videoconvert takes them.
        gst::init().unwrap();
        let convert = gst::ElementFactory::make("videoconvert").build().unwrap();
        if convert.find_property("n-threads").is_some() {
            assert!(set_from_str(&convert, "n-threads", "4"));
            assert_eq!(convert.property::<u32>("n-threads"), 4);
        }
    }

    #[test]
    fn software_encoders_leave_half_of_an_arm_boards_cores_to_the_desktop() {
        assert_eq!(software_threads(4, "aarch64"), 2);
        assert_eq!(software_threads(1, "arm"), 1);
        assert_eq!(software_threads(4, "x86_64"), 4);
        assert_eq!(software_threads(32, "x86_64"), 8);
    }

    #[test]
    fn numbers_are_brought_within_range() {
        let spec = glib::ParamSpecUInt::builder("key-int-max")
            .minimum(0)
            .maximum(1024)
            .build();
        let value = within_range(&spec, 3600u32.to_value()).unwrap();
        assert_eq!(value.get::<u32>(), Ok(1024));
        let value = within_range(&spec, 30u32.to_value()).unwrap();
        assert_eq!(value.get::<u32>(), Ok(30));
    }

    #[test]
    fn values_an_encoder_does_not_take_are_skipped() {
        gst::init().unwrap();
        let Ok(element) = gst::ElementFactory::make("videotestsrc").build() else {
            return;
        };
        // An unknown pattern, an unknown property, a number out of range.
        assert!(!set_from_str(&element, "pattern", "no-such-pattern"));
        assert!(!set_from_str(&element, "no-such-property", "1"));
        assert!(set_from_str(&element, "pattern", "ball"));
        assert!(set_from_str(&element, "num-buffers", "-5"));
        assert_eq!(element.property::<i32>("num-buffers"), -1);
    }
}
