// SPDX-License-Identifier: AGPL-3.0-only
//! `--check-video`: codes a few pictures with the system's video encoder
//! and says how it went, to see whether video layers can work here.

use std::time::Instant;

use vitral_proto::Codec;
use vitral_sender::Result;
use vitral_video::{Acceleration, Encoder, EncoderConfig};

pub mod stress;

const SIZE: (u32, u32) = (1280, 720);
const PICTURES: u32 = 60;

/// Codes [`PICTURES`] pictures of a moving pattern and prints, for each,
/// the time it took and its size.
pub fn video() -> Result<()> {
    let config = EncoderConfig::new(Codec::H264, SIZE.0, SIZE.1, 60, Acceleration::HardwareOnly);
    println!(
        "H.264 encoder available: {}",
        Encoder::available(Codec::H264, Acceleration::HardwareOnly)
    );
    let started = Instant::now();
    let mut encoder = Encoder::new(config)?;
    println!(
        "started {} in {} ms",
        encoder.element(),
        started.elapsed().as_millis()
    );
    let (mut total, mut keyframes, mut slowest) = (0usize, 0, 0u128);
    for n in 0..PICTURES {
        let pixels = pattern(n);
        let began = Instant::now();
        let coded = encoder.encode(&pixels, n == 0)?;
        let took = began.elapsed().as_millis();
        slowest = slowest.max(took);
        let bytes: usize = coded.iter().map(|c| c.data.len()).sum();
        total += bytes;
        keyframes += coded.iter().filter(|c| c.keyframe).count();
        if n < 5 || n % 15 == 0 {
            println!(
                "picture {n}: {} coded, {bytes} bytes, {took} ms{}",
                coded.len(),
                if coded.iter().any(|c| c.keyframe) {
                    ", key frame"
                } else {
                    ""
                }
            );
        }
    }
    println!(
        "{PICTURES} pictures: {total} bytes ({:.2} Mbit/s at 60 a second), {keyframes} key \
         frames, slowest {slowest} ms",
        total as f64 * 8.0 * 60.0 / f64::from(PICTURES) / 1e6
    );
    if total == 0 {
        return Err("the encoder coded nothing".into());
    }
    Ok(())
}

/// A picture of bars that move with `n`.
fn pattern(n: u32) -> Vec<u32> {
    let (w, h) = SIZE;
    (0..h)
        .flat_map(|y| {
            (0..w).map(move |x| {
                let v = (x + y + n * 8) & 0xff;
                (v << 16) | ((((x / 40) * 20) & 0xff) << 8) | (255 - v)
            })
        })
        .collect()
}
