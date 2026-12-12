// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`]: the player, a stream decoded against a simulated
//! sound card, and the whole thread on the stand-in output that writes to a
//! file, as CI has no sound card.

use std::time::Duration;

use opus::{Application, Bitrate, Channels, Encoder};

use super::player::{next_gain, Player, FADE_MS, RATE};
use super::stream::Stream;
use super::*;

/// 10 ms of stereo at 48 kHz.
const FRAME: usize = 480;
/// A fade at 48 kHz, in frames.
const FADE: usize = (FADE_MS as usize) * 48;

/// Packets of a 440 Hz tone at half scale, coded as the senders code it.
fn tone(packets: usize) -> Vec<Vec<u8>> {
    let mut encoder = Encoder::new(RATE, Channels::Stereo, Application::Audio).unwrap();
    encoder.set_bitrate(Bitrate::Bits(112_000)).unwrap();
    encoder.set_inband_fec(true).unwrap();
    encoder.set_packet_loss_perc(5).unwrap();
    let mut t = 0usize;
    (0..packets)
        .map(|_| {
            let pcm: Vec<f32> = (0..FRAME)
                .flat_map(|_| {
                    let s = 0.5 * (2.0 * std::f32::consts::PI * 440.0 * t as f32 / 48_000.0).sin();
                    t += 1;
                    [s, s]
                })
                .collect();
            encoder.encode_vec_float(&pcm, 1500).unwrap()
        })
        .collect()
}

#[test]
fn the_player_waits_for_its_buffer_then_plays_and_says_when_it_ran_dry() {
    let mut p = Player::default();
    p.set_target(20.0, false);
    let ten_ms = vec![0.25f32; FRAME * 2];
    p.push(&ten_ms, 2);
    let mut out = vec![1.0f32; FRAME * 2];
    // 10 ms held, 20 asked for: silence, and no underrun.
    p.fill(&mut out, 2, RATE);
    assert!(out.iter().all(|&s| s == 0.0));
    assert!(!p.heard().playing);
    p.push(&ten_ms, 2);
    p.fill(&mut out, 2, RATE);
    // It fades in, then plays the sound as it is.
    assert!(out[0] < 0.01);
    assert!(out[..FADE * 2].windows(2).all(|w| w[1] >= w[0]));
    assert!(out[FADE * 2..].iter().all(|&s| s == 0.25));
    let heard = p.heard();
    assert!(heard.playing && !heard.ran_dry);
    assert!((heard.held_ms - 10.0).abs() < 0.1);
    // What is left plays, then it runs dry, and says so once.
    p.fill(&mut out, 2, RATE);
    p.fill(&mut out, 2, RATE);
    let heard = p.heard();
    assert!(!heard.playing && heard.ran_dry);
    assert!(!p.heard().ran_dry);
    assert_eq!(p.played.ran_dry, 1);
    // Running dry in silence is no underrun.
    p.set_target(20.0, true);
    p.push(&vec![0.0; FRAME * 4], 2);
    for _ in 0..3 {
        p.fill(&mut out, 2, RATE);
    }
    assert!(!p.heard().ran_dry);
}

/// Plays the fade-in of the player `p` away on a stereo device at 48 kHz.
fn fade_in(p: &mut Player) {
    p.fill(&mut vec![0.0; FADE * 2], 2, RATE);
}

#[test]
fn the_player_fits_the_device_mono_rates_and_bursts() {
    let mut p = Player::default();
    p.set_target(0.0, false);
    // A mono stream plays on both sides; a mono device gets both mixed;
    // a device of four channels gets the two first.
    p.push(&[0.5; 500], 1);
    fade_in(&mut p);
    let mut four = [9.0f32; 8];
    p.fill(&mut four, 4, RATE);
    assert_eq!(four, [0.5, 0.5, 0.0, 0.0, 0.5, 0.5, 0.0, 0.0]);
    p.reset();
    p.push(&[0.2, 0.6].repeat(500), 2);
    fade_in(&mut p);
    let mut mono = [0.0f32; 4];
    p.fill(&mut mono, 1, RATE);
    assert!(mono.iter().all(|&s| (s - 0.4).abs() < 1e-6));
    // At 24 kHz, a frame of the device takes two of the sound.
    p.reset();
    p.push(&vec![0.1; 2 * 400], 2);
    let mut half = vec![0.0f32; 2 * 100];
    p.fill(&mut half, 2, 24_000);
    assert!((p.held_ms() - 200.0 / 48.0).abs() < 0.05);
    // A burst far past the buffer is dropped down to it.
    p.reset();
    p.set_target(30.0, false);
    p.push(&vec![0.1; 2 * 48 * 200], 2);
    p.fill(&mut [0.0; 2], 2, RATE);
    assert!(p.held_ms() <= 30.1, "{}", p.held_ms());
}

#[test]
fn the_gain_fades_out_before_running_dry_and_in_when_sound_comes_again() {
    // Down with what is left, to zero with the last sample.
    assert_eq!(next_gain(1.0, 1000.0, 192), 1.0);
    assert_eq!(next_gain(1.0, 96.0, 192), 0.5);
    assert_eq!(next_gain(0.5, 0.0, 192), 0.0);
    // Up by a sample's step at most.
    assert_eq!(next_gain(0.0, 1000.0, 4), 0.25);
    assert_eq!(next_gain(0.75, 1000.0, 4), 1.0);
}

/// The largest step between two samples of the left channel of `out`.
fn largest_step(out: &[f32]) -> f32 {
    let left: Vec<f32> = out.iter().step_by(2).copied().collect();
    left.windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max)
}

#[test]
fn running_dry_and_dropping_a_burst_play_no_step() {
    let mut p = Player::default();
    p.set_target(10.0, false);
    // Full scale, then dry: the sound fades out instead of stopping.
    p.push(&[1.0; FRAME * 2], 2);
    let mut out = vec![0.0f32; FRAME * 4];
    p.fill(&mut out, 2, RATE);
    assert!(p.heard().ran_dry);
    let step = largest_step(&out);
    assert!(step <= 1.0 / FADE as f32 + 1e-6, "{step}");
    // A ramp plays from a buffer of 30 ms; then a burst holds it 100 ms past
    // the buffer: the 100 ms dropped would jump by 0.48, and the crossfade
    // spreads the jump over a fade.
    p.reset();
    p.set_target(30.0, false);
    let ramp: Vec<f32> = (0..48 * 170).flat_map(|i| [i as f32 * 1e-4; 2]).collect();
    let (first, burst) = ramp.split_at(48 * 40 * 2);
    p.push(first, 2);
    let mut out = vec![0.0f32; 48 * 8 * 2 + FRAME * 2];
    let (before, after) = out.split_at_mut(48 * 8 * 2);
    p.fill(before, 2, RATE);
    p.push(burst, 2);
    p.fill(after, 2, RATE);
    assert!(p.held_ms() < 31.0, "{}", p.held_ms());
    let step = largest_step(&out[48 * 8 * 2 - 2..]);
    assert!(step < 0.48 / FADE as f32 + 1e-3, "{step}");
}

/// Plays `packets` through a stream, one every 10 ms, all but those
/// `dropped`, against a sound card that takes 1 ms every millisecond, and
/// a thread that looks for deadlines as often; returns the player and the
/// stream.
fn simulate(packets: &[Vec<u8>], dropped: &[u32]) -> (Player, Stream) {
    let mut player = Player::default();
    let mut stream = Stream::new(2, 10_000).unwrap();
    let mut out = vec![0.0f32; 48 * 2];
    for ms in 0..packets.len() * 10 {
        let now = ms as f64;
        if ms % 10 == 0 && !dropped.contains(&(ms as u32 / 10)) {
            let seq = ms / 10;
            let captured = seq as u64 * 10_000;
            stream.packet(&mut player, seq as u32 + 7, captured, &packets[seq], now);
        }
        stream.deadline(&mut player, now);
        player.fill(&mut out, 2, RATE);
    }
    (player, stream)
}

#[test]
fn a_stream_plays_its_tone_and_conceals_what_was_dropped() {
    let packets = tone(100);
    let (player, stream) = simulate(&packets, &[]);
    let played = player.played;
    // A second of 440 Hz, less the buffer at the start.
    assert!((400..=445).contains(&played.rises), "{played:?}");
    let rms = (played.energy / played.sounding as f64).sqrt();
    assert!((0.3..0.4).contains(&rms), "{rms}");
    assert_eq!(stream.jitter.stats.lost, 0);
    assert_eq!(played.ran_dry, 0);
    // Packets dropped, two of them in a row, are made up: the tone goes
    // on at about its loudness, and nothing runs dry.
    let (player, stream) = simulate(&packets, &[30, 50, 51]);
    let played = player.played;
    // Concealed when the next came, or at their deadline when the player
    // was about to run dry.
    let stats = stream.jitter.stats;
    assert_eq!(stats.lost + stats.concealed, 3, "{stats:?}");
    assert!((395..=445).contains(&played.rises), "{played:?}");
    assert_eq!(played.ran_dry, 0);
}

#[test]
fn the_thread_plays_on_a_stand_in_device() {
    let dir = std::env::temp_dir().join(format!("vitral-sound-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("played.raw");
    let sound = Sound::start(Output::File(path.clone()));
    let packets = tone(60);
    sound.begin(2, 10_000);
    let start = std::time::Instant::now();
    for (seq, packet) in packets.into_iter().enumerate() {
        sound.packet(seq as u32, seq as u64 * 10_000, packet);
        let due = start + Duration::from_millis(10) * (seq as u32 + 1);
        std::thread::sleep(due.saturating_duration_since(std::time::Instant::now()));
    }
    std::thread::sleep(Duration::from_millis(100));
    sound.stop();
    std::thread::sleep(Duration::from_millis(50));
    let bytes = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let left: Vec<f32> = bytes
        .chunks_exact(8)
        .map(|f| f32::from_le_bytes([f[0], f[1], f[2], f[3]]))
        .collect();
    let rises = left
        .windows(2)
        .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
        .count();
    // 600 ms of a 440 Hz tone, less its buffer, on a loaded machine, and up
    // to 200 ms of the tone concealed after the last packet.
    assert!(
        (180..=360).contains(&rises),
        "{rises} rises in {} frames",
        left.len()
    );
    assert!(left.iter().any(|s| s.abs() > 0.3));
}
