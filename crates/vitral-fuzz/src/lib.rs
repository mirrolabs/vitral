// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzzing harnesses for the decoder, the codec, the receiver core, the engine and the links.
//!
//! Each public function takes arbitrary bytes and panics only if it finds a
//! bug. They are driven two ways:
//!
//! - by `cargo fuzz` (libFuzzer, coverage-guided) through the targets in the
//!   repository's `fuzz/` directory, on a nightly toolchain;
//! - by the randomised tests in `tests/random.rs`, on the stable toolchain, as
//!   part of `cargo test` on every platform.
//!
//! | Harness | Property |
//! |---------|----------|
//! | [`decode`] | The decoder never panics, and every message it accepts encodes back to the same bytes. |
//! | [`codec`] | Pixel decoding never panics or over-allocates, and what it returns has the declared size. |
//! | [`receiver`] | No message stream, however hostile, makes the receiver core panic or exceed its limits. |
//! | [`session`] | Whatever the engine is asked to do, the receiver accepts every message it produces and shows exactly what a reference model predicts. |
//! | [`cursor_lane`] | Opening arbitrary cursor datagrams and audio lane records never panics. |
//! | [`input`] | No input from a receiver, however hostile, makes the sender panic; a pen's touches, lifts and departures are never dropped, and its steps follow a tablet's order, each value in its range. |

use std::collections::BTreeMap;

use vitral_codec::Policy;
use vitral_engine::{Engine, EngineConfig, Placement};
use vitral_proto::{caps, Chroma, Message, Rect, Role, VERSION};
use vitral_receiver_core::{Event, Limits, Receiver};

mod input;
mod session;

pub use input::input;
pub use session::session;
use session::ModelLayer;

/// Limits small enough to reach every boundary quickly.
pub const LIMITS: Limits = Limits {
    max_cache_bytes: 4 << 20,
    max_layers: 32,
    max_outputs: 4,
};

/// Decodes one payload. Anything accepted must be canonical: encoding it again
/// gives back the input, byte for byte.
pub fn decode(data: &[u8]) {
    if let Ok(msg) = vitral_proto::decode(data) {
        assert_eq!(
            vitral_proto::encode(&msg),
            data,
            "{} is not canonical",
            msg.kind()
        );
    }
}

/// Decodes pixel data. Layout: one byte for the encoding (`0` raw, `1` LZ4,
/// `2` Lz4Sub, `3` Zstandard, `4` Packed, `5` raw Zstd UI-dict, `6` Delta),
/// two bytes for the expected pixel count, then the data. The pixels are
/// one row; a delta's differences are added to a row of their own.
pub fn codec(data: &[u8]) {
    let mut input = Bytes(data);
    let mode = input.byte() % 7;
    let expected = usize::from(input.u16()) % 4097;
    if mode == 5 {
        let mut out = vec![0u8; expected.saturating_mul(3)];
        let _ = vitral_codec::zstd::decode_with_ui_dict(input.rest(), &mut out);
        return;
    }
    let encoding = match mode {
        0 => vitral_proto::Encoding::Raw,
        1 => vitral_proto::Encoding::Lz4,
        2 => vitral_proto::Encoding::Lz4Sub,
        3 => vitral_proto::Encoding::Zstd,
        4 => vitral_proto::Encoding::Packed,
        _ => vitral_proto::Encoding::Delta,
    };
    let width = (expected as u32).max(1);
    if let Ok(mut pixels) = vitral_codec::decode(encoding, input.rest(), expected, width) {
        assert_eq!(pixels.len(), expected);
        if encoding == vitral_proto::Encoding::Delta {
            // Differences over a row the receiver holds: coded again over
            // that row, plain or as a delta, the sum comes back exactly.
            let shown = pattern(expected, mode, 5);
            let mut sum = shown.clone();
            vitral_codec::add_differences(&mut sum, &pixels);
            for policy in [Policy::PreferPacked, Policy::CompactPacked] {
                let (encoding, bytes) = vitral_codec::encode_over(&sum, &shown, width, policy);
                let mut rebuilt = vitral_codec::decode(encoding, &bytes, expected, width)
                    .expect("what the codec encodes decodes");
                if encoding == vitral_proto::Encoding::Delta {
                    let differences = std::mem::replace(&mut rebuilt, shown.clone());
                    vitral_codec::add_differences(&mut rebuilt, &differences);
                }
                assert_eq!(rebuilt, sum);
            }
            pixels = sum;
        }
        for policy in [
            Policy::RawOnly,
            Policy::PreferLz4,
            Policy::PreferFiltered,
            Policy::Compact,
            Policy::PreferPacked,
            Policy::CompactPacked,
            Policy::CompactPackedDict,
        ] {
            let (encoding, bytes) = vitral_codec::encode(&pixels, width, policy);
            assert_eq!(
                vitral_codec::decode(encoding, &bytes, expected, width).as_deref(),
                Ok(&pixels[..])
            );
        }
    }
}

/// Fuzzes the authenticated WebTransport cursor datagram lane (`CursorOpener`)
/// and the WebTransport audio lane framer/decryptor (`lane::Records` + `Opener`).
pub fn cursor_lane(data: &[u8]) {
    use vitral_transport::{cursor_lane as cur, lane};

    let mut input = Bytes(data);
    let mut key = [0u8; cur::KEY_LEN];
    for b in &mut key {
        *b = input.byte();
    }
    let mut opener = cur::CursorOpener::default();
    let mut sealer = cur::CursorSealer::new(&key);
    opener.install(&key);

    // Interleave arbitrary/mutated datagrams with authentic sealed moves.
    let mut last_seq = 0u64;
    let mut audio_records = lane::Records::default();
    let mut audio_opener = lane::Opener::default();
    audio_opener.start(Some(&key));
    while !input.is_empty() {
        let tag = input.byte();
        match tag % 3 {
            0 => {
                let len = usize::from(input.byte() % 64);
                let chunk = input.take(len);
                let _ = opener.open(chunk);
            }
            1 => {
                let msg = Message::CursorMove {
                    output: u16::from(input.byte() % 4),
                    x: i32::from(input.u16() as i16),
                    y: i32::from(input.u16() as i16),
                    visible: input.byte() & 1 == 0,
                };
                if let Ok(mut datagram) = sealer.seal(&msg) {
                    let seq = u64::from_le_bytes(datagram[..8].try_into().unwrap());
                    if tag & 8 != 0 {
                        let at = usize::from(input.byte()) % datagram.len();
                        datagram[at] ^= 1;
                        assert_eq!(opener.open(&datagram), None);
                    } else if seq > last_seq {
                        assert_eq!(opener.open(&datagram), Some(msg));
                        last_seq = seq;
                        // Immediate replay must always be rejected.
                        assert_eq!(opener.open(&datagram), None);
                    }
                }
            }
            _ => {
                let len = usize::from(input.byte() % 96);
                let chunk = input.take(len);
                if let Ok(recs) = audio_records.push(chunk) {
                    for rec in recs {
                        let _ = audio_opener.open(&rec);
                    }
                }
            }
        }
    }
}

/// Plays a hostile sender against the receiver core. Layout: four bytes with
/// the capabilities the sender offers (exercising all 32 capability bits,
/// including `TILES_4K`, `ZSTD_DICT`, and `CURSOR_DATAGRAMS`), then frames of
/// `[u16 length][payload]`.
/// The session stops at the first error, as a real receiver closes the link.
/// The receiver announces every capability, video codecs included, and
/// "decodes" each video frame into a picture of its layer's size.
/// Returns how many messages the receiver accepted.
pub fn receiver(data: &[u8]) -> usize {
    let mut input = Bytes(data);
    let mut receiver = Receiver::with_caps(LIMITS, caps::ALL).with_more_caps(caps::more::ALL);
    let mut video_sizes = BTreeMap::new();
    receiver
        .handle(Message::Hello {
            version: VERSION,
            role: Role::Sender,
            caps: input.u32(),
        })
        .expect("a valid hello is accepted");
    let mut accepted = 0;
    while !input.is_empty() {
        let len = usize::from(input.u16());
        let Ok(msg) = vitral_proto::decode(input.take(len)) else {
            continue;
        };
        match receiver.handle(msg) {
            Err(_) => break,
            Ok(Some(Event::VideoCreated {
                layer,
                width,
                height,
                ..
            })) => {
                video_sizes.insert(layer, (width * height) as usize);
            }
            Ok(Some(Event::VideoDestroyed { layer })) => {
                video_sizes.remove(&layer);
            }
            Ok(Some(Event::VideoFrame { layer, data, .. })) => {
                let picture = fake_decode(&data, video_sizes[&layer]);
                receiver
                    .set_video_picture(layer, &picture)
                    .expect("a picture of the layer's size");
            }
            Ok(_) => {}
        }
        accepted += 1;
        assert!(receiver.cache_bytes() <= LIMITS.max_cache_bytes);
    }
    let outputs: Vec<u16> = receiver.outputs().collect();
    let mut picture = Vec::new();
    for output in outputs {
        let (width, height) = receiver.present(output, &mut picture).unwrap();
        assert_eq!(picture.len(), width as usize * height as usize);
    }
    accepted
}

/// Reads arbitrary input as a sequence of small values; zeros once exhausted.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    fn byte(&mut self) -> u8 {
        let Some((first, rest)) = self.0.split_first() else {
            return 0;
        };
        self.0 = rest;
        *first
    }
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes([self.byte(), self.byte()])
    }
    fn u32(&mut self) -> u32 {
        u32::from_le_bytes([self.byte(), self.byte(), self.byte(), self.byte()])
    }
    fn take(&mut self, n: usize) -> &'a [u8] {
        let (head, tail) = self.0.split_at(n.min(self.0.len()));
        self.0 = tail;
        head
    }
    fn rest(&mut self) -> &'a [u8] {
        self.take(self.0.len())
    }
    /// A side between 1 and 48 pixels.
    fn size(&mut self) -> u32 {
        u32::from(self.byte() % 48) + 1
    }
    fn rect(&mut self) -> Rect {
        Rect::new(
            u32::from(self.byte() % 48),
            u32::from(self.byte() % 48),
            self.size(),
            self.size(),
        )
    }
    /// Usually a rectangle inside `layer`; sometimes an arbitrary one, so
    /// that out-of-bounds calls are exercised too.
    fn rect_in(&mut self, layer: Option<&ModelLayer>) -> Rect {
        match layer {
            Some(l) if self.byte() % 8 != 0 => {
                let x = u32::from(self.byte()) % l.width;
                let y = u32::from(self.byte()) % l.height;
                let w = 1 + u32::from(self.byte()) % (l.width - x);
                let h = 1 + u32::from(self.byte()) % (l.height - y);
                Rect::new(x, y, w, h)
            }
            _ => self.rect(),
        }
    }
}

/// Pixels with runs and gradients, so both raw and LZ4 paths are exercised.
fn pattern(len: usize, seed: u8, run: u8) -> Vec<u32> {
    let run = usize::from(run % 16) + 1;
    (0..len)
        .map(|i| ((i / run) as u32).wrapping_mul(u32::from(seed) * 0x0001_0101 + 1) & 0x00ff_ffff)
        .collect()
}

/// Stands for a video decoder: a picture of `len` pixels that depends on
/// the frame's bytes.
fn fake_decode(data: &[u8], len: usize) -> Vec<u32> {
    let seed = data.first().copied().unwrap_or(0);
    pattern(len, seed, data.get(1).copied().unwrap_or(0))
}
