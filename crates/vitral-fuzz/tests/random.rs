// SPDX-License-Identifier: AGPL-3.0-only
//! Randomised runs of every harness on the stable toolchain.
//!
//! Inputs are random bytes and mutations of valid messages, from a fixed seed,
//! so a failure reproduces exactly. Set `VITRAL_FUZZ_ITERATIONS` for longer
//! runs and `VITRAL_FUZZ_SEED` to explore other inputs:
//!
//! ```sh
//! VITRAL_FUZZ_ITERATIONS=200000 cargo test --release -p vitral-fuzz
//! ```

use vitral_proto::{caps, encode, Chroma, Codec, Encoding, Message, Rect, Role, VERSION};

#[path = "random/messages.rs"]
mod messages;
use messages::{input_of, second_word, window_list};

/// xorshift64*: small, fast and good enough to generate test inputs.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn byte(&mut self) -> u8 {
        self.next() as u8
    }
    fn bytes(&mut self, max_len: usize) -> Vec<u8> {
        let len = self.below(max_len + 1);
        (0..len).map(|_| self.byte()).collect()
    }
    /// Flips, overwrites, inserts, removes or truncates a few bytes.
    fn mutate(&mut self, mut data: Vec<u8>) -> Vec<u8> {
        for _ in 0..=self.below(4) {
            let at = self.below(data.len());
            match self.below(5) {
                0 if !data.is_empty() => data[at] ^= 1 << self.below(8),
                1 if !data.is_empty() => data[at] = self.byte(),
                2 => data.insert(at.min(data.len()), self.byte()),
                3 if !data.is_empty() => {
                    data.remove(at);
                }
                _ => data.truncate(at),
            }
        }
        data
    }
}

/// A video layer's chroma: 4:4:4 one time in four.
fn chroma(r: &mut Rng) -> Chroma {
    if r.below(4) == 0 {
        Chroma::Yuv444
    } else {
        Chroma::Yuv420
    }
}

fn iterations() -> usize {
    std::env::var("VITRAL_FUZZ_ITERATIONS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3_000)
}

fn rng(stream: u64) -> Rng {
    let seed = std::env::var("VITRAL_FUZZ_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0x5eed_u64);
    // splitmix64 finaliser: every seed and stream gives an unrelated state.
    let mut z = seed
        .wrapping_add(stream.wrapping_mul(0x9e37_79b9_7f4a_7c15))
        .wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    Rng((z ^ (z >> 31)) | 1)
}

/// A valid message with small identifiers, so streams refer to each other.
fn message(r: &mut Rng) -> Message {
    let kind = r.below(32);
    message_of(r, kind)
}

/// Side of the outputs and layers set up by [`setup`].
const SIDE: u32 = 24;

/// Messages that create outputs 0 to 3, layers 0 to 3 and video layer 4, so
/// a stream that follows refers to things that exist.
fn setup(r: &mut Rng) -> Vec<Message> {
    let mut msgs: Vec<Message> = (0..4)
        .map(|output| Message::OutputConfig {
            output,
            width: SIDE,
            height: SIDE,
            refresh_mhz: 60_000,
        })
        .collect();
    msgs.extend((0..4).map(|layer| Message::LayerCreate {
        layer,
        output: r.below(4) as u16,
        width: SIDE,
        height: SIDE,
    }));
    msgs.push(Message::VideoCreate {
        layer: 4,
        output: r.below(4) as u16,
        width: SIDE,
        height: SIDE,
        codec: Codec::PREFERENCE[r.below(3)],
        chroma: chroma(r),
    });
    msgs
}

fn message_of(r: &mut Rng, kind: usize) -> Message {
    let small = |r: &mut Rng| r.below(4) as u32;
    let side = |r: &mut Rng| 1 + r.below(SIDE as usize) as u32;
    // Mostly inside a SIDE x SIDE layer, sometimes not.
    let rect = |r: &mut Rng| {
        let (x, y) = (r.below(SIDE as usize) as u32, r.below(SIDE as usize) as u32);
        if r.below(8) == 0 {
            Rect::new(x, y, side(r), side(r))
        } else {
            let w = 1 + r.below((SIDE - x) as usize) as u32;
            let h = 1 + r.below((SIDE - y) as usize) as u32;
            Rect::new(x, y, w, h)
        }
    };
    match kind {
        0 => Message::Hello {
            version: VERSION,
            role: Role::Sender,
            caps: r.below(4) as u32,
        },
        1 => Message::OutputConfig {
            output: small(r) as u16,
            width: side(r),
            height: side(r),
            refresh_mhz: 60_000,
        },
        2 => Message::LayerCreate {
            layer: small(r),
            output: small(r) as u16,
            width: side(r),
            height: side(r),
        },
        3 => Message::LayerDestroy { layer: small(r) },
        4 => Message::LayerPlace {
            layer: small(r),
            x: r.below(40) as i32 - 20,
            y: r.below(40) as i32 - 20,
            z: r.below(5) as i16 - 2,
            visible: r.below(2) == 0,
        },
        5 => {
            let rect = rect(r);
            let pixels: Vec<u32> = (0..rect.area()).map(|i| (i as u32 / 3) * 0x10203).collect();
            let policy = match r.below(4) {
                0 => vitral_codec::Policy::RawOnly,
                1 => vitral_codec::Policy::PreferLz4,
                2 => vitral_codec::Policy::PreferPacked,
                _ => vitral_codec::Policy::CompactPackedDict,
            };
            let (encoding, data) = vitral_codec::encode(&pixels, rect.w, policy);
            Message::LayerUpdate {
                layer: small(r),
                rect,
                encoding,
                data,
            }
        }
        6 => Message::LayerCopy {
            layer: small(r),
            src: rect(r),
            dst_x: r.below(24) as u32,
            dst_y: r.below(24) as u32,
        },
        7 => {
            let (w, h) = (1 + r.below(6) as u16, 1 + r.below(6) as u16);
            Message::CursorImage {
                width: w,
                height: h,
                hot_x: r.below(usize::from(w)) as u16,
                hot_y: r.below(usize::from(h)) as u16,
                pixels: (0..u32::from(w) * u32::from(h))
                    .map(|i| i.wrapping_mul(0x8100_0011))
                    .collect(),
            }
        }
        8 => Message::CursorMove {
            output: small(r) as u16,
            x: r.below(40) as i32 - 10,
            y: r.below(40) as i32 - 10,
            visible: r.below(2) == 0,
        },
        9 => Message::Commit {
            output: small(r) as u16,
            seq: r.next(),
            sent_us: r.next(),
        },
        11 => Message::PointerMotion {
            output: small(r) as u16,
            x: r.below(400) as i32 - 50,
            y: r.below(400) as i32 - 50,
        },
        12 => Message::PointerButton {
            button: 0x110 + small(r),
            pressed: r.below(2) == 0,
        },
        13 => Message::PointerAxis {
            horizontal: r.below(481) as i32 - 240,
            vertical: r.below(481) as i32 - 240,
        },
        14 => Message::Key {
            key: r.below(256) as u32,
            pressed: r.below(2) == 0,
        },
        15 => Message::CursorShape {
            name: ["default", "text", "pointer", "none", "ew-resize"][r.below(5)].into(),
        },
        // Video messages mostly refer to video layer 4.
        16 => Message::VideoCreate {
            layer: 3 + r.below(3) as u32,
            output: small(r) as u16,
            width: 2 * (1 + r.below(12) as u32),
            height: 2 * (1 + r.below(12) as u32),
            codec: Codec::PREFERENCE[r.below(3)],
            chroma: chroma(r),
        },
        17 => Message::VideoFrame {
            layer: 3 + r.below(2) as u32,
            keyframe: r.below(3) == 0,
            data: r.bytes(32).into_iter().chain([1]).collect(),
        },
        18 => Message::VideoKeyframeRequest { layer: small(r) },
        19 => Message::Goodbye {
            reason: r.below(3) as u8,
        },
        20 if r.below(2) == 0 => Message::Screens {
            screens: vec![vitral_proto::Screen {
                id: r.below(3) as u16,
                width: side(r),
                height: side(r),
                scale: 100,
                x: 0,
                y: 0,
            }],
        },
        20 => Message::ScreenSize {
            width: side(r),
            height: side(r),
        },
        21 => Message::DisplayRate {
            hz: (r.next() % 1000 + 1) as u16,
        },
        22 => Message::TileKeep {
            layer: small(r),
            src: rect(r),
            slot: (r.next() % u64::from(vitral_proto::TILE_SLOTS_4K + 8)) as u16,
        },
        23 => Message::TileDraw {
            slot: (r.next() % u64::from(vitral_proto::TILE_SLOTS_4K + 8)) as u16,
            layer: small(r),
            dst_x: r.below(SIDE as usize) as u32,
            dst_y: r.below(SIDE as usize) as u32,
        },
        24 => {
            let mut key = [0u8; 32];
            for b in &mut key {
                *b = r.byte();
            }
            Message::CursorLane { key }
        }
        25 => Message::VideoScale {
            layer: 4,
            width: 2 * (1 + r.below(12) as u32),
            height: 2 * (1 + r.below(12) as u32),
        },
        26 => Message::VideoMask {
            layer: 4,
            tile: 16,
            bits: vec![r.byte()],
        },
        27 => Message::AudioStart {
            codec: vitral_proto::AudioCodec::Opus,
            channels: 2,
            frame_us: 10_000,
            key: (r.below(2) == 0).then_some([r.byte(); 32]),
        },
        28 => Message::AudioPacket {
            seq: r.next() as u32,
            captured_us: r.next(),
            data: r.bytes(32).into_iter().chain([0xfc]).collect(),
        },
        29 => window_list(r),
        30 if r.below(4) == 0 => Message::Features {
            caps: [0, vitral_proto::caps::more::ALL, u32::MAX][r.below(3)],
        },
        30 => Message::WindowRequest {
            action: r.below(3) as u8,
            id: small(r),
            screen: r.below(4) as u8,
        },
        31 if r.below(3) == 0 => Message::TextFocus {
            focused: r.below(2) == 0,
        },
        31 if r.below(2) == 0 => Message::ScreenOptions {
            mode: r.below(2) as u8,
            screen: [0, 3, vitral_proto::NO_SCREEN][r.below(3)],
            width: SIDE * r.below(2) as u32,
            height: SIDE,
            scale: [0, 100, 150, 400][r.below(4)],
            flags: r.below(8) as u8,
        },
        31 => Message::ScreenRequest {
            action: vitral_proto::screen_request::SCALE,
            value: [0, 125, 200][r.below(3)],
        },
        _ => Message::Ack {
            output: small(r) as u16,
            seq: r.next(),
            sent_us: r.next(),
        },
    }
}

#[test]
fn decoder() {
    let mut r = rng(1);
    for _ in 0..iterations() {
        let data = if r.below(3) == 0 {
            r.bytes(64)
        } else {
            // A sender's message, or a receiver's input now and then.
            let valid = if r.below(4) == 0 {
                encode(&input_of(&mut r))
            } else {
                encode(&message(&mut r))
            };
            r.mutate(valid)
        };
        vitral_fuzz::decode(&data);
    }
}

#[test]
fn codec() {
    let mut r = rng(2);
    for _ in 0..iterations() {
        let len = if r.below(6) == 0 {
            1024 + r.below(1024)
        } else {
            r.below(300)
        };
        let pixels: Vec<u32> = (0..len).map(|i| (i as u32 / 7) * 0x0f0f).collect();
        let policy = match r.below(6) {
            0 => vitral_codec::Policy::RawOnly,
            1 => vitral_codec::Policy::PreferLz4,
            2 => vitral_codec::Policy::PreferFiltered,
            3 => vitral_codec::Policy::Compact,
            4 => vitral_codec::Policy::PreferPacked,
            _ => vitral_codec::Policy::CompactPackedDict,
        };
        let (encoding, data) = vitral_codec::encode(&pixels, pixels.len().max(1) as u32, policy);
        let tag = match encoding {
            Encoding::Raw => 0,
            Encoding::Lz4 => 1,
            Encoding::Lz4Sub => 2,
            Encoding::Zstd => 3,
            Encoding::Packed => 4,
            Encoding::Delta => 6,
        };
        let mut input = vec![tag];
        input.extend_from_slice(&(pixels.len() as u16).to_le_bytes());
        input.extend_from_slice(&data);
        let input = if r.below(4) == 0 {
            input
        } else {
            r.mutate(input)
        };
        vitral_fuzz::codec(&input);
    }
}

#[test]
fn cursor_lane() {
    let mut r = rng(5);
    for _ in 0..iterations() {
        let data = r.bytes(256);
        vitral_fuzz::cursor_lane(&data);
    }
}

#[test]
fn receiver() {
    let mut r = rng(3);
    let mut accepted = 0;
    for _ in 0..iterations() {
        // Half of the senders offer video and modern features (tiles 4K, Zstd dict, cursor lane).
        let offered = if r.below(2) == 0 {
            caps::ALL
        } else {
            caps::LZ4 | caps::LAYER_COPY | caps::TILES | caps::PACKED | (r.next() as u32)
        };
        let mut stream = offered.to_le_bytes().to_vec();
        let mut msgs = setup(&mut r);
        // Mostly placements, updates, copies, tiles, cursor lane, video frames, and commits.
        msgs.extend((0..r.below(40)).map(|_| {
            let kind = match r.below(14) {
                0 => r.below(29),
                10 => 17,
                11 => 22,
                12 => 23,
                13 => 24,
                1 | 2 => 4,
                3 | 4 => 5,
                5 => 6,
                6 => 8,
                _ => 9,
            };
            message_of(&mut r, kind)
        }));
        for msg in msgs {
            let mut payload = encode(&msg);
            if r.below(8) == 0 {
                payload = r.mutate(payload);
            }
            stream.extend_from_slice(&(payload.len() as u16).to_le_bytes());
            stream.extend_from_slice(&payload);
        }
        accepted += vitral_fuzz::receiver(&stream);
    }
    eprintln!("receiver: {accepted} messages accepted");
    // Guard against a harness that silently stops early.
    assert!(accepted > iterations(), "only {accepted} messages accepted");
}

#[test]
fn input() {
    let mut r = rng(5);
    let mut accepted = 0;
    for _ in 0..iterations() {
        // What the receiver offers: every input, or something else.
        let offered = if r.below(8) == 0 {
            r.next() as u32
        } else {
            caps::ALL
        };
        let mut stream = offered.to_le_bytes().to_vec();
        stream.extend(second_word(&mut r, offered));
        for _ in 0..r.below(64) {
            let mut payload = encode(&input_of(&mut r));
            if r.below(16) == 0 {
                payload = r.mutate(payload);
            }
            stream.push(payload.len() as u8);
            stream.extend(payload);
        }
        accepted += vitral_fuzz::input(&stream);
    }
    eprintln!("input: {accepted} messages accepted");
    // Guard against a harness that silently stops early.
    assert!(accepted > iterations(), "only {accepted} messages accepted");
}

#[test]
fn session() {
    let mut r = rng(4);
    let mut checked = 0;
    for _ in 0..iterations() {
        // Settings, then two outputs and four visible layers, then random
        // operations. Opcodes: 0 add output, 1 create, 3 place.
        let mut data = vec![r.byte(), r.byte(), r.byte()];
        for output in 0..2 {
            data.extend_from_slice(&[0, output, 0, 31, 31]);
        }
        for layer in 0..4 {
            let output = layer % 2;
            data.extend_from_slice(&[1, output, layer, r.byte(), r.byte()]);
            data.extend_from_slice(&[3, output, layer, r.byte(), r.byte(), r.byte(), 1]);
        }
        data.extend(r.bytes(400));
        checked += vitral_fuzz::session(&data);
    }
    eprintln!("session: {checked} non-empty frames checked against the model");
    // Guard against a harness that silently stops early.
    assert!(checked > iterations() / 4, "only {checked} frames checked");
}
