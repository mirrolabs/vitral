// SPDX-License-Identifier: AGPL-3.0-only
//! The native receiver shows video layers as the browser receiver does:
//! clipped to the output, in the tiles of their mask, never while hidden.
//! The decoders here are stand-ins, but for [`system_decoders_show_what_was_coded`].

use vitral_proto::{caps, Chroma, Codec, Encoding, Message, Rect, Role, VERSION};
use vitral_receiver_core::{Event, Limits, Receiver};
use vitral_video::VideoError;

use super::{Asked, Decode, Start, Videos, GIVE_UP};

/// The colour of the stand-in decoders' pictures, and of the exact layer
/// below the video.
const VIDEO: u32 = 0x00aa_bbcc;
const BELOW: u32 = 0x0011_1111;

/// A stand-in decoder: a picture of [`VIDEO`] for every frame, at once or
/// only when polled; or a failure for every frame.
struct Fake {
    picture: Vec<u32>,
    late: bool,
    broken: bool,
    pending: bool,
}

impl Decode for Fake {
    fn decode(&mut self, _keyframe: bool, _data: &[u8]) -> Result<Option<&[u32]>, VideoError> {
        if self.broken {
            return Err(VideoError::Codec("broken".into()));
        }
        self.pending = self.late;
        Ok((!self.late).then_some(self.picture.as_slice()))
    }

    fn poll(&mut self) -> Result<Option<&[u32]>, VideoError> {
        let pending = std::mem::take(&mut self.pending);
        Ok(pending.then_some(self.picture.as_slice()))
    }
}

fn fake(width: u32, height: u32, late: bool, broken: bool) -> Box<dyn Decode> {
    Box::new(Fake {
        picture: vec![VIDEO; width as usize * height as usize],
        late,
        broken,
        pending: false,
    })
}

fn at_once(_: Codec, _: Chroma, w: u32, h: u32) -> Result<Box<dyn Decode>, VideoError> {
    Ok(fake(w, h, false, false))
}

fn late(_: Codec, _: Chroma, w: u32, h: u32) -> Result<Box<dyn Decode>, VideoError> {
    Ok(fake(w, h, true, false))
}

fn broken(_: Codec, _: Chroma, w: u32, h: u32) -> Result<Box<dyn Decode>, VideoError> {
    Ok(fake(w, h, false, true))
}

fn none(codec: Codec, _: Chroma, _: u32, _: u32) -> Result<Box<dyn Decode>, VideoError> {
    Err(VideoError::Unavailable(codec))
}

/// A receiver with its video layers, fed as the session feeds them.
struct Lab {
    receiver: Receiver,
    videos: Videos,
    asked: Vec<Asked>,
    seq: u64,
}

/// The output's size: what the layer, padded to multiples of 16, covers.
const OUTPUT: (u32, u32) = (40, 24);
const PADDED: (u32, u32) = (48, 32);
/// System encoder/decoder round-trip size: wide enough for software encoders
/// such as Microsoft's `H264 Encoder MFT`, which reject sub-64px frames.
const SYSTEM_OUTPUT: (u32, u32) = (120, 88);
const SYSTEM_PADDED: (u32, u32) = (128, 96);
const LAYER: u32 = 7;

impl Lab {
    /// An output of [`OUTPUT`] showing an exact layer of [`BELOW`] and, over
    /// it, a video layer of [`PADDED`] in `chroma`, decoded by `start`.
    fn new(start: Start, codec: Codec, chroma: Chroma) -> Self {
        Self::with_size(start, codec, chroma, OUTPUT, PADDED)
    }

    fn with_size(
        start: Start,
        codec: Codec,
        chroma: Chroma,
        output: (u32, u32),
        padded: (u32, u32),
    ) -> Self {
        let mut lab = Self {
            receiver: Receiver::with_caps(Limits::default(), caps::ALL),
            videos: Videos::with_start(start),
            asked: Vec::new(),
            seq: 0,
        };
        let (w, h) = output;
        lab.feed(Message::Hello {
            version: VERSION,
            role: Role::Sender,
            caps: caps::ALL,
        });
        lab.feed(Message::OutputConfig {
            output: 0,
            width: w,
            height: h,
            refresh_mhz: 60_000,
        });
        lab.feed(Message::LayerCreate {
            layer: 1,
            output: 0,
            width: w,
            height: h,
        });
        lab.feed(Message::LayerUpdate {
            layer: 1,
            rect: Rect::new(0, 0, w, h),
            encoding: Encoding::Raw,
            data: BELOW.to_le_bytes().repeat(w as usize * h as usize),
        });
        lab.place(1, 0, true);
        lab.feed(Message::VideoCreate {
            layer: LAYER,
            output: 0,
            width: padded.0,
            height: padded.1,
            codec,
            chroma,
        });
        lab.place(LAYER, 1, true);
        lab
    }

    fn place(&mut self, layer: u32, z: i16, visible: bool) {
        self.feed(Message::LayerPlace {
            layer,
            x: 0,
            y: 0,
            z,
            visible,
        });
    }

    /// One message, as `Session::apply` takes it.
    fn feed(&mut self, msg: Message) {
        if matches!(msg, Message::Commit { .. }) {
            let asked = self.videos.poll(&mut self.receiver);
            self.asked.extend(asked);
        }
        let event = self.receiver.handle(msg).expect("a valid message");
        let asked = match event {
            Some(Event::VideoCreated {
                layer,
                codec,
                chroma,
                width,
                height,
            }) => self.videos.created(layer, codec, chroma, width, height),
            Some(Event::VideoFrame {
                layer,
                keyframe,
                data,
            }) => self
                .videos
                .frame(&mut self.receiver, layer, keyframe, &data),
            Some(Event::VideoDestroyed { layer }) => {
                self.videos.destroyed(layer);
                None
            }
            _ => None,
        };
        self.asked.extend(asked);
    }

    fn frame(&mut self, keyframe: bool, data: Vec<u8>) {
        self.feed(Message::VideoFrame {
            layer: LAYER,
            keyframe,
            data,
        });
    }

    /// Commits the output: what it shows then.
    fn commit(&mut self) -> Vec<u32> {
        self.seq += 1;
        self.feed(Message::Commit {
            output: 0,
            seq: self.seq,
            sent_us: 0,
        });
        self.receiver.output(0).expect("output").pixels.clone()
    }
}

#[test]
fn a_padded_layer_is_clipped_to_the_output() {
    let mut lab = Lab::new(at_once, Codec::Hevc, Chroma::Yuv420);
    assert!(lab.commit().iter().all(|&p| p == BELOW), "no picture yet");
    lab.frame(true, vec![1]);
    let shown = lab.commit();
    assert_eq!(shown.len(), (OUTPUT.0 * OUTPUT.1) as usize);
    assert!(shown.iter().all(|&p| p == VIDEO));
    assert!(lab.asked.is_empty());
}

#[test]
fn a_masked_layer_shows_only_in_its_tiles() {
    let mut lab = Lab::new(at_once, Codec::Av1, Chroma::Yuv420);
    lab.frame(true, vec![1]);
    // 48 by 32 in tiles of 16: 3 by 2; the first and the last only.
    lab.feed(Message::VideoMask {
        layer: LAYER,
        tile: 16,
        bits: vec![0b10_0001],
    });
    let shown = lab.commit();
    let at = |x: usize, y: usize| shown[y * OUTPUT.0 as usize + x];
    assert_eq!(at(0, 0), VIDEO);
    assert_eq!(at(15, 15), VIDEO);
    assert_eq!(at(16, 0), BELOW, "tile 1 is clear");
    assert_eq!(at(0, 16), BELOW, "tile 3 is clear");
    // The last tile, clipped by the output: its part inside it.
    assert_eq!(at(32, 16), VIDEO);
    assert_eq!(at(39, 23), VIDEO);
    assert_eq!(at(31, 23), BELOW);
}

#[test]
fn a_picture_decoded_late_goes_with_the_next_commit() {
    let mut lab = Lab::new(late, Codec::Vp9, Chroma::Yuv420);
    lab.frame(true, vec![1]);
    assert!(lab.commit().iter().all(|&p| p == VIDEO));
}

#[test]
fn a_hidden_layer_shows_what_is_below_until_its_next_picture() {
    let mut lab = Lab::new(at_once, Codec::H264, Chroma::Yuv420);
    lab.frame(true, vec![1]);
    assert_eq!(lab.commit()[0], VIDEO);
    lab.place(LAYER, 1, false);
    lab.frame(false, vec![2]);
    assert_eq!(lab.commit()[0], BELOW, "hidden");
    lab.place(LAYER, 1, true);
    assert_eq!(lab.commit()[0], BELOW, "shown again, no new picture yet");
    lab.frame(false, vec![3]);
    assert_eq!(lab.commit()[0], VIDEO);
}

#[test]
fn a_decoder_that_keeps_failing_is_given_up() {
    let mut lab = Lab::new(broken, Codec::Hevc, Chroma::Yuv420);
    for _ in 0..GIVE_UP + 2 {
        lab.frame(true, vec![1]);
        lab.frame(false, vec![1]);
    }
    let asked = std::mem::take(&mut lab.asked);
    assert_eq!(
        asked,
        vec![Asked::KeyFrame(LAYER); GIVE_UP as usize - 1],
        "asked again at each failure but the last; never for a frame that waits for a key frame"
    );
    assert!(lab.commit().iter().all(|&p| p == BELOW));
}

#[test]
fn a_layer_without_a_decoder_shows_what_is_below() {
    let mut lab = Lab::new(none, Codec::Av1, Chroma::Yuv420);
    for _ in 0..GIVE_UP + 1 {
        lab.frame(true, vec![1]);
    }
    assert!(lab.asked.is_empty(), "nothing to ask: no decoder starts");
    assert!(lab.commit().iter().all(|&p| p == BELOW));
}

#[test]
fn a_444_layer_that_does_not_decode_links_again_in_420() {
    let lab = Lab::new(none, Codec::Hevc, Chroma::Yuv444);
    assert_eq!(lab.asked, [Asked::Link420], "no 4:4:4 decoder starts");
    let mut lab = Lab::new(broken, Codec::Av1, Chroma::Yuv444);
    lab.frame(true, vec![1]);
    assert_eq!(lab.asked, [Asked::Link420], "the first failure");
}

#[test]
fn no_444_is_offered_once_its_decoder_failed() {
    super::give_up_444();
    assert_eq!(super::caps() & caps::VIDEO_444, 0);
    assert_eq!(super::caps() & !caps::VIDEO, 0, "video bits only");
}

/// The system's decoders, as the receiver uses them: the frames of the
/// processor's encoders, in each codec both have here, are decoded and
/// composed into the output, clipped and masked, close to the pictures
/// coded. Skipped for codecs this system cannot code and decode.
#[test]
fn system_decoders_show_what_was_coded() {
    use vitral_video::{Acceleration, Encoder, EncoderConfig};
    let (w, h) = SYSTEM_PADDED;
    let mut ran = Vec::new();
    for codec in Codec::PREFERENCE {
        if !Encoder::available(codec, Acceleration::AllowSoftware)
            || vitral_video::Decoder::decoding(codec).is_none()
        {
            eprintln!("no {codec:?} encoder or decoder here; skipped");
            continue;
        }
        let config = EncoderConfig::new(codec, w, h, 30, Acceleration::AllowSoftware);
        let mut encoder = Encoder::new(config).expect("encoder");
        let mut lab = Lab::with_size(
            super::system_decoder,
            codec,
            Chroma::Yuv420,
            SYSTEM_OUTPUT,
            SYSTEM_PADDED,
        );
        // The left 16px column only: tiles of 16, 8 by 6 (1 byte per row).
        lab.feed(Message::VideoMask {
            layer: LAYER,
            tile: 16,
            bits: vec![0b0000_0001; (h / 16) as usize],
        });
        let picture: Vec<u32> = (0..h)
            .flat_map(|y| (0..w).map(move |x| ((x * 255 / w) << 16) | ((y * 255 / h) << 8) | 0x80))
            .collect();
        let mut shown = Vec::new();
        for t in 0..8 {
            for f in encoder.encode(&picture, t == 0).expect("encode") {
                lab.frame(f.keyframe, f.data);
            }
            shown = lab.commit();
        }
        assert!(lab.asked.is_empty(), "{codec:?}: {:?}", lab.asked);
        let ow = SYSTEM_OUTPUT.0 as usize;
        let channel = |p: u32, s: u32| i64::from((p >> s) & 0xff);
        let error = |a: u32, b: u32| -> i64 {
            (0..3)
                .map(|c| (channel(a, c * 8) - channel(b, c * 8)).abs())
                .sum()
        };
        let mut sum = 0;
        for y in 0..SYSTEM_OUTPUT.1 as usize {
            for x in 0..ow {
                let p = shown[y * ow + x];
                if x < 16 {
                    sum += error(p, picture[y * w as usize + x]);
                } else {
                    assert_eq!(p, BELOW, "{codec:?}: ({x}, {y}) is masked out");
                }
            }
        }
        let mean = sum / (3 * 16 * SYSTEM_OUTPUT.1 as i64);
        assert!(mean < 12, "{codec:?}: mean error {mean}");
        eprintln!("{codec:?}: decoded and shown, mean error {mean} per channel");
        ran.push(codec);
    }
    if std::env::var_os("VITRAL_VIDEO_ROUND_TRIP").is_some() {
        assert!(!ran.is_empty(), "no codec could be coded and decoded here");
    }
}
