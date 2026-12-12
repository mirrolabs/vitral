// SPDX-License-Identifier: AGPL-3.0-only

use vitral_proto::Codec;

use crate::{encoder_caps, Acceleration, Encoder, EncoderConfig, VideoError};

/// A picture that moves with `t`, smooth enough to encode well.
fn picture(width: u32, height: u32, t: u32) -> Vec<u32> {
    (0..height)
        .flat_map(|y| {
            (0..width).map(move |x| {
                let r = (x * 4 + t * 3) & 0xff;
                let g = (y * 4 + t * 5) & 0xff;
                let b = (x + y + t * 7) & 0xff;
                r << 16 | g << 8 | b
            })
        })
        .collect()
}

#[test]
fn sizes_must_be_even() {
    for (w, h) in [(0, 16), (15, 16), (16, 9)] {
        let config = EncoderConfig::new(Codec::Vp9, w, h, 30, Acceleration::AllowSoftware);
        assert!(matches!(
            Encoder::new(config),
            Err(VideoError::InvalidSize | VideoError::Unavailable(_))
        ));
    }
}

/// No software H.264 encoder is used on Linux: only a hardware one may
/// provide H.264.
#[cfg(not(windows))]
#[test]
fn software_h264_is_never_used() {
    assert!(
        !Encoder::available(Codec::H264, Acceleration::AllowSoftware) || {
            // Only a hardware encoder may provide it.
            Encoder::available(Codec::H264, Acceleration::HardwareOnly)
        }
    );
    let software_only =
        encoder_caps(Acceleration::AllowSoftware) & !encoder_caps(Acceleration::HardwareOnly);
    assert_eq!(software_only & Codec::H264.cap(), 0);
}

/// On Windows the processor codes H.264 only, with Windows' own encoder
/// where no GPU has one: never HEVC or AV1, which cost it too much for each
/// picture's time.
#[cfg(windows)]
#[test]
fn software_codes_only_h264_on_windows() {
    for codec in [Codec::Hevc, Codec::Av1, Codec::Vp9] {
        assert!(
            !Encoder::available(codec, Acceleration::AllowSoftware)
                || Encoder::available(codec, Acceleration::HardwareOnly),
            "{codec:?} by the processor"
        );
    }
    let software_only =
        encoder_caps(Acceleration::AllowSoftware) & !encoder_caps(Acceleration::HardwareOnly);
    assert_eq!(software_only & !Codec::H264.cap(), 0);
}

/// Every software encoder of this system gives one coded picture per
/// picture, starting with a key frame, and a key frame when asked.
#[test]
fn software_encoders_give_one_frame_per_picture() {
    let (width, height) = (96, 64);
    for codec in [Codec::Av1, Codec::Hevc, Codec::Vp9] {
        if !Encoder::available(codec, Acceleration::AllowSoftware) {
            eprintln!("no {codec:?} encoder here; skipped");
            continue;
        }
        let config = EncoderConfig::new(codec, width, height, 30, Acceleration::AllowSoftware);
        let mut encoder = Encoder::new(config).expect("encoder");
        let mut frames = Vec::new();
        for t in 0..12 {
            let coded = encoder
                .encode(&picture(width, height, t), t == 8)
                .expect("encode");
            assert_eq!(coded.len(), 1, "{} kept a picture back", encoder.element());
            frames.extend(coded);
        }
        assert!(frames[0].keyframe, "{}: first frame", encoder.element());
        assert!(
            frames[8].keyframe,
            "{}: requested key frame",
            encoder.element()
        );
        assert!(
            frames[1..8].iter().all(|f| !f.keyframe),
            "{}: unrequested key frames",
            encoder.element()
        );
        assert!(frames.iter().all(|f| !f.data.is_empty()));
        assert_eq!(
            encoder.encode(&[0; 3], false).unwrap_err().to_string(),
            VideoError::WrongPictureSize.to_string()
        );
    }
}

/// The encoders keep near the bit rate asked for: a setting that defeats
/// it, as a quantizer limit can, gives ten times more.
#[test]
fn software_encoders_follow_the_bit_rate() {
    let (width, height, fps) = (216, 122, 30);
    for codec in [Codec::Av1, Codec::Hevc, Codec::Vp9] {
        if !Encoder::available(codec, Acceleration::AllowSoftware) {
            continue;
        }
        let config = EncoderConfig::new(codec, width, height, fps, Acceleration::AllowSoftware);
        let mut encoder = Encoder::new(config).expect("encoder");
        let mut bytes = 0;
        for t in 0..2 * fps {
            let frames = encoder.encode(&picture(width, height, t), false).unwrap();
            bytes += frames.iter().map(|f| f.data.len()).sum::<usize>();
        }
        let bitrate = bytes as u32 * 8 / 2;
        assert!(
            bitrate < 3 * config.bitrate,
            "{}: {bitrate} bit/s for a target of {}",
            encoder.element(),
            config.bitrate
        );
    }
}

#[test]
fn bitrate_scales_sublinearly_and_caps_for_wifi() {
    let f30 = EncoderConfig::new(Codec::H264, 1920, 1080, 30, Acceleration::HardwareOnly);
    let f120 = EncoderConfig::new(Codec::H264, 1920, 1080, 120, Acceleration::HardwareOnly);
    assert!(f120.bitrate > f30.bitrate);
    assert!(f120.bitrate < f30.bitrate * 2);

    let hi = EncoderConfig::new(Codec::H264, 2560, 1600, 120, Acceleration::HardwareOnly);
    assert_eq!(hi.bitrate, 30_000_000);
}

/// HEVC goes as Annex B, a key frame with the parameter sets a decoder needs
/// before it (VPS, SPS, PPS: NAL unit types 32 to 34).
#[test]
fn hevc_key_frames_carry_their_parameter_sets() {
    let (width, height) = (128, 96);
    if !Encoder::available(Codec::Hevc, Acceleration::AllowSoftware) {
        eprintln!("no HEVC encoder here; skipped");
        return;
    }
    let config = EncoderConfig::new(Codec::Hevc, width, height, 30, Acceleration::AllowSoftware);
    let mut encoder = Encoder::new(config).expect("encoder");
    let frame = encoder
        .encode(&picture(width, height, 0), true)
        .expect("encode")
        .remove(0);
    assert!(frame.keyframe);
    let types: Vec<u8> = frame
        .data
        .windows(4)
        .filter(|w| w[..3] == [0, 0, 1])
        .map(|w| (w[3] >> 1) & 0x3f)
        .collect();
    for parameter_set in [32, 33, 34] {
        assert!(types.contains(&parameter_set), "NAL types {types:?}");
    }
}

/// The `general_profile_idc` of the first HEVC SPS in an Annex B stream.
fn hevc_profile(stream: &[u8]) -> Option<u8> {
    let at = stream
        .windows(4)
        .position(|w| w[..3] == [0, 0, 1] && (w[3] >> 1) & 0x3f == 33)?;
    // The NAL header (2 bytes), the parameter set ids and sub-layer count
    // (1), then the profile's space, tier and idc.
    Some(stream.get(at + 3 + 3)? & 0x1f)
}

/// The `seq_profile` of the first AV1 sequence header in a temporal unit.
fn av1_profile(mut stream: &[u8]) -> Option<u8> {
    while let Some((&header, rest)) = stream.split_first() {
        let kind = (header >> 3) & 0xf;
        let rest = rest.get(usize::from((header >> 2) & 1)..)?;
        // Every OBU carries its size here (av1parse's obu-stream).
        let (mut size, mut used) = (0usize, 0);
        while let Some(&b) = rest.get(used) {
            size |= usize::from(b & 0x7f) << (7 * used);
            used += 1;
            if b & 0x80 == 0 {
                break;
            }
        }
        let payload = rest.get(used..used + size)?;
        if kind == 1 {
            return Some(payload.first()? >> 5);
        }
        stream = &rest[used + size..];
    }
    None
}

/// A layer asked in 4:2:0 is coded in 4:2:0, whatever the encoder would
/// take first: x265 takes 4:4:4 first, and coded Main 4:4:4 for receivers
/// told Main.
#[test]
fn layers_are_coded_in_420() {
    let (width, height) = (128, 96);
    for codec in [Codec::Hevc, Codec::Av1] {
        if !Encoder::available(codec, Acceleration::AllowSoftware) {
            eprintln!("no {codec:?} encoder here; skipped");
            continue;
        }
        let config = EncoderConfig::new(codec, width, height, 30, Acceleration::AllowSoftware);
        let mut encoder = Encoder::new(config).expect("encoder");
        let frame = encoder
            .encode(&picture(width, height, 0), true)
            .expect("encode")
            .remove(0);
        let profile = match codec {
            Codec::Hevc => hevc_profile(&frame.data),
            _ => av1_profile(&frame.data),
        };
        // HEVC Main (1), AV1 Main (0): 4:2:0.
        let main = if codec == Codec::Hevc { 1 } else { 0 };
        assert_eq!(profile, Some(main), "{} from {codec:?}", encoder.element());
    }
}

/// What the software encoders code, this system's decoders give back: a
/// picture close to the one coded, at its size. H.264 has a software
/// encoder on Windows only (Windows' own); on Windows it is the codec every
/// system has, so its round trip must run there.
#[test]
fn coded_pictures_decode_back() {
    use crate::Decoder;
    let (width, height) = (96, 64);
    let mut ran = Vec::new();
    for codec in [Codec::H264, Codec::Av1, Codec::Hevc, Codec::Vp9] {
        if !Encoder::available(codec, Acceleration::AllowSoftware) || !Decoder::available(codec) {
            eprintln!("no {codec:?} encoder or decoder here; skipped");
            continue;
        }
        let config = EncoderConfig::new(codec, width, height, 30, Acceleration::AllowSoftware);
        let mut encoder = Encoder::new(config).expect("encoder");
        let mut decoder =
            Decoder::new(codec, crate::Chroma::Yuv420, width, height).expect("decoder");
        let mut last = None;
        for t in 0..10 {
            let original = picture(width, height, t);
            for frame in encoder.encode(&original, t == 0).expect("encode") {
                if let Some(decoded) = decoder.decode(frame.keyframe, &frame.data).expect("decode")
                {
                    last = Some((decoded.to_vec(), t));
                }
            }
        }
        let (decoded, t) = last.unwrap_or_else(|| panic!("{codec:?}: no picture decoded"));
        assert_eq!(decoded.len(), (width * height) as usize, "{codec:?}");
        let original = picture(width, height, t);
        let channel = |p: u32, shift: u32| i64::from((p >> shift) & 0xff);
        let error: i64 = original
            .iter()
            .zip(&decoded)
            .map(|(&a, &b)| {
                (0..3)
                    .map(|c| (channel(a, c * 8) - channel(b, c * 8)).abs())
                    .sum::<i64>()
            })
            .sum::<i64>()
            / (3 * original.len() as i64);
        assert!(error < 12, "{codec:?}: mean error {error} per channel");
        eprintln!("{codec:?}: decoded back, mean error {error} per channel");
        ran.push(codec);
    }
    if std::env::var_os("VITRAL_VIDEO_ROUND_TRIP").is_some() {
        assert!(!ran.is_empty(), "no codec could be coded and decoded here");
    }
}

/// x265's bit rate changes while it codes; libaom's does not, and a new
/// encoder is made for it instead.
#[cfg(all(target_os = "linux", feature = "gstreamer"))]
#[test]
fn an_encoder_that_takes_a_new_bit_rate_while_it_codes_keeps_its_stream() {
    let cases = [
        (Codec::Hevc, "x265enc", true),
        (Codec::Av1, "av1enc", false),
    ];
    for (codec, element, live) in cases {
        let config = EncoderConfig::new(codec, 128, 96, 30, Acceleration::AllowSoftware);
        let Ok(mut encoder) = Encoder::new(config) else {
            eprintln!("no {element} here; skipped");
            continue;
        };
        if encoder.element() != element {
            continue;
        }
        assert!(!encoder
            .encode(&picture(128, 96, 0), true)
            .unwrap()
            .is_empty());
        let lower = config.bitrate / 2;
        assert_eq!(encoder.set_bitrate(lower).is_ok(), live, "{element}");
        let expected = if live { lower } else { config.bitrate };
        assert_eq!(encoder.config().bitrate, expected, "{element}");
        // It goes on coding, with no key frame asked for.
        let frames = encoder.encode(&picture(128, 96, 1), false).unwrap();
        assert!(frames.iter().all(|f| !f.data.is_empty()), "{element}");
    }
}
