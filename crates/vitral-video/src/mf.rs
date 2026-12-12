// SPDX-License-Identifier: AGPL-3.0-only
//! Windows: AV1, HEVC and H.264 through the system's hardware encoders,
//! which Media Foundation offers (`vitral-win32`), in the system's order;
//! with [`Acceleration::AllowSoftware`], Windows' own H.264 encoder, on the
//! processor, where no graphics card has one. On a computer with two GPUs, the environment
//! variable `VITRAL_VIDEO_ENCODER` names the encoder to use by a part of its
//! name, such as `VITRAL_VIDEO_ENCODER=nvidia`. Decoding is in [`decode`].

mod decode;

pub use decode::Decoder;

use vitral_proto::Codec;
use vitral_win32::video::{self, Format};

use crate::{Acceleration, ActiveTiles, Chroma, CodedFrame, EncoderConfig, VideoError};

/// Names the encoder to use, by a part of its name.
const ENCODER_VARIABLE: &str = "VITRAL_VIDEO_ENCODER";

fn only() -> Option<String> {
    std::env::var(ENCODER_VARIABLE)
        .ok()
        .filter(|v| !v.trim().is_empty())
}

/// An encoder for one video layer.
pub struct Encoder {
    config: EncoderConfig,
    encoder: video::Encoder,
    /// How long the last picture took to convert and to code.
    split: Option<(std::time::Duration, std::time::Duration)>,
}

impl Encoder {
    /// The names of this system's hardware encoders, the preferred first.
    pub fn hardware_names() -> Vec<String> {
        video::names()
    }

    /// The hardware encoders listed but impossible to make: none here, as
    /// Media Foundation lists only those it can activate.
    pub fn broken_names() -> Vec<String> {
        Vec::new()
    }

    /// True if this system has an encoder for `codec` that works: on a
    /// graphics card, or with [`Acceleration::AllowSoftware`], for H.264, on
    /// the processor. A card may list an encoder that will not start, so
    /// each is tried once, on a picture, and only one that codes it counts.
    pub fn available(codec: Codec, acceleration: Acceleration) -> bool {
        use std::collections::HashMap;
        use std::sync::{Mutex, OnceLock};
        static TRIED: OnceLock<Mutex<HashMap<(u8, bool), bool>>> = OnceLock::new();
        let Some(format) = format(codec) else {
            return false;
        };
        let software = software(format, acceleration);
        if !video::available(format, software, only().as_deref()) {
            return false;
        }
        let tried = TRIED.get_or_init(Mutex::default);
        if let Some(&works) = tried
            .lock()
            .ok()
            .and_then(|t| t.get(&(codec as u8, software)).copied())
            .as_ref()
        {
            return works;
        }
        // As in the last run, and tried again meanwhile for the next one
        // ([`crate::tried`]); else tried now.
        let key = crate::tried::key(
            &format!("{codec:?}"),
            software,
            &video::names(),
            only().as_deref(),
        );
        let works = match crate::tried::remembered(&key) {
            Some(works) => {
                let _ = std::thread::Builder::new()
                    .name("encoder check".into())
                    .spawn(move || {
                        crate::tried::remember(&key, codes_a_picture(codec, acceleration))
                    });
                works
            }
            None => {
                let works = codes_a_picture(codec, acceleration);
                crate::tried::remember(&key, works);
                works
            }
        };
        if let Ok(mut t) = tried.lock() {
            t.insert((codec as u8, software), works);
        }
        works
    }

    /// Whether this system codes `codec` in 4:4:4 in hardware: not here.
    /// Media Foundation's encoders are set up with an NV12 input type; which
    /// hardware encoders take a 4:4:4 one is to be checked on Windows PCs
    /// first (`docs/video-444.md`), so Windows codes 4:2:0 only.
    pub fn available_444(_codec: Codec) -> bool {
        false
    }

    /// Starts the first of the system's encoders for the codec that works,
    /// in 4:2:0 whatever the chroma asked ([`Self::chroma`]).
    pub fn new(config: EncoderConfig) -> Result<Self, VideoError> {
        let EncoderConfig { width, height, .. } = config;
        if width == 0 || height == 0 || width % 2 != 0 || height % 2 != 0 {
            return Err(VideoError::InvalidSize);
        }
        let Some(format) = format(config.codec) else {
            return Err(VideoError::Unavailable(config.codec));
        };
        let encoder = video::Encoder::new(
            video::Settings {
                format,
                software: software(format, config.acceleration),
                width,
                height,
                fps: config.fps,
                bitrate: config.bitrate,
                buffer_pictures: config.buffer_pictures,
            },
            only().as_deref(),
        )
        .map_err(VideoError::Codec)?;
        // Which card codes the video, once for each encoder: on a laptop
        // with two cards, the one that draws the screen codes it fastest.
        static NAMED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        if let Ok(mut named) = NAMED.lock() {
            if !named.iter().any(|n| n == encoder.name()) {
                named.push(encoder.name().to_owned());
                eprintln!(
                    "vitral-video: {:?} pictures of {width}x{height} are coded by {}",
                    config.codec,
                    encoder.name()
                );
            }
        }
        if let Some(why) = encoder.instead() {
            // Once: every video area starts an encoder.
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| {
                eprintln!(
                    "vitral-video: the encoder asked for cannot start ({why}); \
                     videos are coded by {} instead",
                    encoder.name()
                );
            });
        }
        Ok(Self {
            config,
            encoder,
            split: None,
        })
    }

    /// The system encoder in use, for logs.
    /// Sets the bit rate of the running encoder, in bits per second, with no
    /// key frame; fails where the encoder does not take it.
    pub fn set_bitrate(&mut self, bitrate: u32) -> Result<(), VideoError> {
        self.encoder
            .set_bitrate(bitrate)
            .map_err(VideoError::Codec)?;
        self.config.bitrate = bitrate;
        Ok(())
    }

    /// How long the last picture took to convert to the encoder's format,
    /// and to code.
    pub fn split(&self) -> Option<(std::time::Duration, std::time::Duration)> {
        self.split
    }

    pub fn element(&self) -> &str {
        self.encoder.name()
    }

    pub fn config(&self) -> &EncoderConfig {
        &self.config
    }

    /// The chroma coded: always 4:2:0 here.
    pub fn chroma(&self) -> Chroma {
        Chroma::Yuv420
    }

    /// Encodes one picture, XRGB8888 of the configured size, as a key frame
    /// if asked. Returns the coded pictures ready: normally this one.
    pub fn encode(
        &mut self,
        pixels: &[u32],
        keyframe: bool,
    ) -> Result<Vec<CodedFrame>, VideoError> {
        let (width, height) = (self.config.width as usize, self.config.height as usize);
        if pixels.len() != width * height {
            return Err(VideoError::WrongPictureSize);
        }
        let start = std::time::Instant::now();
        let (coded, converted) = self
            .encoder
            .encode_xrgb(pixels, keyframe)
            .map_err(VideoError::Codec)?;
        self.split = Some((converted, start.elapsed().saturating_sub(converted)));
        Ok(coded
            .into_iter()
            .map(|c| CodedFrame {
                keyframe: c.keyframe,
                data: c.data,
            })
            .collect())
    }

    /// Encodes one picture, XRGB8888 of the configured size, updating only the
    /// active tiles of `active` inside the encoder's NV12 cache when possible
    /// so static tiles stay identical for encoder skip blocks.
    pub fn encode_masked(
        &mut self,
        pixels: &[u32],
        keyframe: bool,
        active: Option<ActiveTiles<'_>>,
    ) -> Result<Vec<CodedFrame>, VideoError> {
        let (width, height) = (self.config.width as usize, self.config.height as usize);
        if pixels.len() != width * height {
            return Err(VideoError::WrongPictureSize);
        }
        let mask = active.map(|a| vitral_win32::nv12::TileMask {
            tile: a.tile as usize,
            columns: a.columns as usize,
            rows: a.rows as usize,
            shown: a.shown,
        });
        let start = std::time::Instant::now();
        let (coded, converted) = self
            .encoder
            .encode_xrgb_masked(pixels, keyframe, mask)
            .map_err(VideoError::Codec)?;
        self.split = Some((converted, start.elapsed().saturating_sub(converted)));
        Ok(coded
            .into_iter()
            .map(|c| CodedFrame {
                keyframe: c.keyframe,
                data: c.data,
            })
            .collect())
    }
}

/// The format Media Foundation codes `codec` in, if it codes it.
fn format(codec: Codec) -> Option<Format> {
    match codec {
        Codec::H264 => Some(Format::H264),
        Codec::Hevc => Some(Format::Hevc),
        Codec::Av1 => Some(Format::Av1),
        Codec::Vp9 => None,
    }
}

/// True if the processor may code `format`: Windows' own H.264 encoder, and
/// only if allowed. Software HEVC and AV1 cost too much of the processor
/// for each picture's time.
fn software(format: Format, acceleration: Acceleration) -> bool {
    format == Format::H264 && acceleration == Acceleration::AllowSoftware
}

/// True if an encoder for `codec` starts and codes a picture: a black one
/// of 1280 by 720, as a key frame.
fn codes_a_picture(codec: Codec, acceleration: Acceleration) -> bool {
    let config = EncoderConfig::new(codec, 1280, 720, 60, acceleration);
    let Ok(mut encoder) = Encoder::new(config) else {
        return false;
    };
    encoder
        .encode(&vec![0; 1280 * 720], true)
        .is_ok_and(|frames| frames.iter().any(|f| f.keyframe))
}
