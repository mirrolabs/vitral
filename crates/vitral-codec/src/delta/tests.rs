// SPDX-License-Identifier: AGPL-3.0-only
//! Delta updates are exact, refuse malformed data, and are chosen only
//! where they are smaller; `delta_sizes_of_realistic_updates` prints what
//! they save.

use super::*;
use crate::{decode, Policy};

/// Every policy a sender may use.
const POLICIES: [Policy; 7] = [
    Policy::RawOnly,
    Policy::PreferLz4,
    Policy::PreferFiltered,
    Policy::Compact,
    Policy::PreferPacked,
    Policy::CompactPacked,
    Policy::CompactPackedDict,
];

/// A small deterministic generator (xorshift32).
struct Rng(u32);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
    fn below(&mut self, n: u32) -> u32 {
        self.next() % n
    }
}

/// A page of anti-aliased text on white, `width` by `height`: lines of
/// words whose glyphs have grey edges with coloured fringes, a grey
/// sidebar and a photograph-like block.
fn page(width: u32, height: u32, seed: u32) -> Vec<u32> {
    let mut rng = Rng(seed | 1);
    let mut px = vec![0x00ff_ffff; (width * height) as usize];
    for y in 0..height {
        for x in 0..width.min(220) {
            px[(y * width + x) as usize] = 0x00f2_f3f5;
        }
    }
    // Text: lines 18 pixels high every 26, glyphs 7 to 10 pixels wide.
    let mut line = 30;
    while line + 18 < height {
        let mut x = 260 + rng.below(20);
        while x + 12 < width - 40 {
            if rng.below(7) == 0 {
                x += 8; // a space
                continue;
            }
            let glyph_w = 7 + rng.below(4);
            let stroke = rng.next();
            for gy in 0..18 {
                for gx in 0..glyph_w {
                    let bit = (stroke.rotate_left(gx * 3 + gy) & 7) as i32;
                    let ink = match bit {
                        0..=2 => 0,
                        3 | 4 => 90 + (gy * 9 % 80) as i32,
                        _ => 235,
                    };
                    if ink == 0 {
                        continue;
                    }
                    let fringe = (gx as i32 - 4) * 6;
                    let c = |d: i32| (255 - (ink + d).clamp(0, 255)) as u32;
                    px[((line + gy) * width + x + gx) as usize] =
                        (c(fringe) << 16) | (c(0) << 8) | c(-fringe);
                }
            }
            x += glyph_w + 1;
        }
        line += 26;
    }
    // A photograph: smooth colours with fine noise.
    let (bx, by) = (width * 2 / 3, height / 5);
    for y in by..(by + height / 3).min(height) {
        for x in bx..(bx + width / 4).min(width) {
            let n = rng.below(9);
            let r = (x * 255 / width + n) & 0xff;
            let g = (y * 255 / height + n / 2) & 0xff;
            let b = ((x + y) * 128 / (width + height) + n) & 0xff;
            px[(y * width + x) as usize] = (r << 16) | (g << 8) | b;
        }
    }
    px
}

/// `pixels` with about `percent` of them, taken at random among the grey
/// edges of glyphs, a few levels lighter or darker: text drawn again with
/// slightly other anti-aliasing.
fn redrawn(pixels: &[u32], percent: u32, seed: u32) -> Vec<u32> {
    let mut rng = Rng(seed | 1);
    let target = pixels.len() * percent as usize / 100;
    let edges: Vec<usize> = (0..pixels.len())
        .filter(|&i| !matches!(pixels[i] & 0xff, 0 | 0xff | 0xf5) && pixels[i] & 0xff < 0xf0)
        .collect();
    let mut out = pixels.to_vec();
    for _ in 0..target {
        let at = edges[rng.below(edges.len() as u32) as usize];
        let step = 1 + rng.below(6) as i32;
        let step = if rng.below(2) == 0 { step } else { -step };
        let [b, g, r, x] = out[at].to_le_bytes();
        let shift = |v: u8| (i32::from(v) + step).clamp(0, 255) as u8;
        out[at] = u32::from_le_bytes([shift(b), shift(g), shift(r), x]);
    }
    out
}

/// A gradient over `width` by `height`, each colour `level` levels up.
fn gradient(width: u32, height: u32, level: u32) -> Vec<u32> {
    (0..width * height)
        .map(|i| {
            let (x, y) = (i % width, i / width);
            let r = (x * 200 / width + level).min(255);
            let g = (y * 200 / height + level).min(255);
            let b = ((x + y) * 100 / (width + height) + 60 + level).min(255);
            (r << 16) | (g << 8) | b
        })
        .collect()
}

/// What a receiver holding `shown` ends with after `(encoding, data)`.
fn applied(shown: &[u32], (encoding, data): &(Encoding, Vec<u8>), width: u32) -> Vec<u32> {
    let values = decode(*encoding, data, shown.len(), width).unwrap();
    if *encoding == Encoding::Delta {
        let mut out = shown.to_vec();
        add_differences(&mut out, &values);
        out
    } else {
        values
    }
}

#[test]
fn byte_arithmetic_matches_each_byte_on_its_own() {
    for a in 0..=255u32 {
        for b in 0..=255u32 {
            let new = u32::from_le_bytes([a as u8, b as u8, (a ^ b) as u8, (255 - a) as u8]);
            let old = u32::from_le_bytes([b as u8, a as u8, (a + b) as u8, (b * 7) as u8]);
            let d = sub(new, old);
            let expected: Vec<u8> = new
                .to_le_bytes()
                .iter()
                .zip(old.to_le_bytes())
                .map(|(n, o)| n.wrapping_sub(o))
                .collect();
            assert_eq!(d.to_le_bytes().to_vec(), expected);
            assert_eq!(add(old, d), new);
        }
    }
}

#[test]
fn every_policy_rebuilds_the_new_pixels_exactly() {
    let (w, h) = (300, 120);
    let before = page(w, h, 3);
    let cases = [
        redrawn(&before, 2, 7),
        before.iter().map(|p| p.wrapping_add(0x0101_0101)).collect(),
        page(w, h, 99),
        before.iter().map(|p| p ^ 0xff00_0000).collect(),
    ];
    for after in &cases {
        for policy in POLICIES {
            let update = encode_over(after, &before, w, policy);
            assert_eq!(&applied(&before, &update, w), after, "{policy:?}");
            let plain = encode(after, w, policy);
            assert!(update.1.len() <= plain.1.len(), "{policy:?}");
        }
    }
}

#[test]
fn small_changes_go_as_a_delta_and_new_pictures_plain() {
    let (w, h) = (300, 120);
    let before = page(w, h, 3);
    let after = redrawn(&before, 2, 7);
    let update = encode_over(&after, &before, w, Policy::PreferPacked);
    assert_eq!(update.0, Encoding::Delta);
    let update = encode_over(&gradient(w, h, 0), &before, w, Policy::PreferPacked);
    assert_ne!(update.0, Encoding::Delta);
    // Raw pixels never go as a delta.
    let update = encode_over(&after, &before, w, Policy::RawOnly);
    assert_eq!(update.0, Encoding::Raw);
}

#[test]
fn malformed_deltas_are_refused() {
    let n = 64;
    // Empty, an unknown inner encoding, a delta inside a delta.
    for data in [vec![], vec![9, 0, 0], vec![5, 0, 0, 0, 0]] {
        assert_eq!(
            decode(Encoding::Delta, &data, n, 8),
            Err(CodecError::Corrupt)
        );
    }
    // Raw differences of the wrong length, and a lying LZ4 size.
    let short = [vec![0], vec![0; n * 4 - 1]].concat();
    assert!(decode(Encoding::Delta, &short, n, 8).is_err());
    let lying = [vec![1], u32::MAX.to_le_bytes().to_vec(), vec![0; 8]].concat();
    assert!(matches!(
        decode(Encoding::Delta, &lying, n, 8),
        Err(CodecError::SizeMismatch { .. })
    ));
    // Exact raw differences decode, to be added.
    let zeros = [vec![0], vec![0; n * 4]].concat();
    assert_eq!(decode(Encoding::Delta, &zeros, n, 8), Ok(vec![0; n]));
}

#[test]
fn a_delta_needs_the_features_of_its_inner_encoding() {
    use vitral_proto::caps;
    assert_eq!(needs(&[]), 0);
    assert_eq!(needs(&[9]), 0);
    assert_eq!(needs(&[0, 1, 2]), 0);
    assert_eq!(needs(&[2, 1, 2]), caps::LZ4_SUB);
    // Packed, as a palette and as planes coded with Zstandard.
    assert_eq!(needs(&[4, 1]), caps::PACKED);
    assert_eq!(needs(&[4, 4]), caps::PACKED | caps::ZSTD);
    assert_eq!(Encoding::Delta.cap_more(), caps::more::DELTA);
    assert_eq!(Encoding::Packed.cap_more(), 0);
}

/// The bytes of `after` over `before` plain, as a delta of subtractions,
/// and as a delta of exclusive ors, under `policy`.
fn sizes(before: &[u32], after: &[u32], width: u32, policy: Policy) -> (usize, usize, usize) {
    let plain = encode(after, width, policy).1.len();
    let sub = 1 + encode(&differences(after, before), width, policy).1.len();
    let xor: Vec<u32> = after.iter().zip(before).map(|(a, b)| a ^ b).collect();
    let xor = 1 + encode(&xor, width, policy).1.len();
    (plain, sub, xor)
}

#[test]
fn delta_sizes_of_realistic_updates() {
    let (w, h) = (1900, 800);
    let before = page(w, h, 3);
    let cases = [
        (
            "(a) page, 2% re-drawn",
            before.clone(),
            redrawn(&before, 2, 7),
        ),
        (
            "(b) gradient, +1 level",
            gradient(w, h, 0),
            gradient(w, h, 1),
        ),
        ("(c) new picture", before.clone(), page(w, h, 99)),
    ];
    for (name, old, new) in &cases {
        for policy in [Policy::PreferPacked, Policy::CompactPacked] {
            let (plain, sub, xor) = sizes(old, new, w, policy);
            let start = std::time::Instant::now();
            let chosen = encode_over(new, old, w, policy);
            let over = start.elapsed();
            let start = std::time::Instant::now();
            let _ = encode(new, w, policy);
            let alone = start.elapsed();
            println!(
                "{name:24} {policy:?}: plain {plain} B, delta {sub} B (xor {xor} B); \
                 sent {:?} {} B; {:.1} ms vs {:.1} ms plain",
                chosen.0,
                chosen.1.len(),
                over.as_secs_f64() * 1e3,
                alone.as_secs_f64() * 1e3,
            );
            assert_eq!(&applied(old, &chosen, w), new);
            if name.starts_with("(c)") {
                assert_ne!(chosen.0, Encoding::Delta, "{name}");
            } else {
                assert_eq!(chosen.0, Encoding::Delta, "{name}");
                assert!(chosen.1.len() * 4 < plain, "{name}: {sub} vs {plain}");
            }
        }
    }
}
