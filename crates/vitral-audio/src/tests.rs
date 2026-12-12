// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of the crate: a tone made here, coded, numbered and sent.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use vitral_proto::{audio_owner, Message};

use crate::capture::tone::Tone;
use crate::encoder::{Encoder, MAX_LOSS_PERCENT};
use crate::hub::Packets;
use crate::{Hub, Sink, Source, CHANNELS, FRAME, FRAME_US, RATE};

mod played;

/// The packets of `seconds` of `hz`, then as long of silence.
fn coded(hz: f32, seconds: usize) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
    let mut encoder = Encoder::new().unwrap();
    let mut tone = Tone::new(hz);
    let frames = seconds * 100;
    let sound = (0..frames)
        .map(|_| encoder.encode(&tone.samples(FRAME)).unwrap().to_vec())
        .collect();
    let silence = vec![0.0; FRAME * CHANNELS];
    let quiet = (0..frames)
        .map(|_| encoder.encode(&silence).unwrap().to_vec())
        .collect();
    (sound, quiet)
}

/// Zero crossings upwards a second, in the first channel.
fn frequency(samples: &[f32]) -> f64 {
    let left: Vec<f32> = samples.iter().step_by(CHANNELS).copied().collect();
    let ups = left
        .windows(2)
        .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
        .count();
    ups as f64 * f64::from(RATE) / left.len() as f64
}

#[test]
fn a_tone_is_coded_as_packets_of_ten_ms_stereo_near_the_bit_rate() {
    let (packets, _) = coded(440.0, 2);
    assert_eq!(packets.len(), 200);
    // The general application looks 6.5 ms ahead (docs/audio.md).
    let mut general =
        opus::Encoder::new(RATE, opus::Channels::Stereo, opus::Application::Audio).unwrap();
    assert_eq!(general.get_lookahead().unwrap(), 312);
    let mut decoder = opus::Decoder::new(RATE, opus::Channels::Stereo).unwrap();
    let mut decoded = Vec::new();
    for p in &packets {
        assert!((3..=1276).contains(&p.len()), "{} bytes", p.len());
        assert_eq!(opus::packet::get_nb_samples(p, RATE).unwrap(), FRAME);
        assert_eq!(
            opus::packet::get_nb_channels(p).unwrap(),
            opus::Channels::Stereo
        );
        let mut out = vec![0.0; FRAME * CHANNELS];
        assert_eq!(decoder.decode_float(p, &mut out, false).unwrap(), FRAME);
        decoded.extend(out);
    }
    let bytes: usize = packets.iter().map(Vec::len).sum();
    let kbits = bytes as f64 * 8.0 / 2.0 / 1000.0;
    assert!((80.0..=160.0).contains(&kbits), "{kbits:.1} kbit/s");
    // What the decoder gives back is the tone: its pitch and loudness,
    // past the first frames, while the decoder settles.
    let settled = &decoded[FRAME * CHANNELS * 10..];
    let hz = frequency(settled);
    assert!((hz - 440.0).abs() < 3.0, "{hz:.1} Hz");
    let rms = (settled.iter().map(|v| v * v).sum::<f32>() / settled.len() as f32).sqrt();
    assert!((rms - 0.25 / 2f32.sqrt()).abs() < 0.02, "rms {rms:.3}");
}

#[test]
fn silence_costs_almost_nothing() {
    let (_, quiet) = coded(440.0, 3);
    let mut numbered = Packets::default();
    let sent: Vec<Message> = quiet
        .iter()
        .enumerate()
        .filter_map(|(i, p)| numbered.next(p, i as u64 * 10_000))
        .collect();
    // Coded as silence within a quarter of a second, then a packet that
    // says so, and only now and then another.
    let first_silent = quiet.iter().position(|p| p.len() <= 2).unwrap();
    assert!(first_silent <= 25, "{first_silent} frames");
    // Past the first second: what a long silence costs.
    let after: Vec<usize> = sent
        .iter()
        .filter_map(|m| match m {
            Message::AudioPacket {
                captured_us, data, ..
            } if *captured_us >= 1_000_000 => Some(data.len()),
            _ => None,
        })
        .collect();
    let bytes: usize = after.iter().sum();
    eprintln!(
        "silence: {} packets, {bytes} bytes of Opus in 2 s after the first",
        after.len()
    );
    assert!(after.len() <= 12, "{} packets in two seconds", after.len());
    assert!(bytes < 200, "{bytes} bytes in two seconds");
}

#[test]
fn sustained_digital_silence_suppresses_dtx_comfort_noise_and_resumes_cleanly() {
    let mut encoder = Encoder::new().unwrap();
    let mut tone = Tone::new(440.0);
    let mut numbered = Packets::default();
    let silence = vec![0.0; FRAME * CHANNELS];
    let mut sent = Vec::new();
    let mut deep_silence_encodes = 0u32;
    let mut frame_index = 0u64;
    let mut push = |samples: &[f32], all_zero: bool| {
        if !numbered.skip_digital_silence(all_zero) {
            if (200..400).contains(&frame_index) {
                deep_silence_encodes += 1;
            }
            let data = encoder.encode(samples).unwrap().to_vec();
            if let Some(msg) = numbered.next_for_input(&data, frame_index * 10_000, all_zero) {
                sent.push((frame_index, msg));
            }
        }
        frame_index += 1;
    };
    // 1 s of tone, 3 s of digital silence, then 1 s of tone again.
    for _ in 0..100 {
        let samples = tone.samples(FRAME);
        push(&samples, false);
    }
    for _ in 0..300 {
        push(&silence, true);
    }
    for _ in 0..100 {
        let samples = tone.samples(FRAME);
        push(&samples, false);
    }
    // Past the first second of silence (frames 200..400), nothing is encoded or sent.
    let during_deep_silence: Vec<_> = sent
        .iter()
        .filter(|(idx, _)| (200..400).contains(idx))
        .collect();
    assert_eq!(
        deep_silence_encodes, 0,
        "expected 0 Opus encode calls during settled digital silence"
    );
    assert!(
        during_deep_silence.is_empty(),
        "expected 0 packets during sustained digital silence, got {}",
        during_deep_silence.len()
    );
    // Sound resumes immediately with consecutive sequence numbers and decodes cleanly.
    let mut decoder = opus::Decoder::new(RATE, opus::Channels::Stereo).unwrap();
    let mut expected_seq = 0u32;
    let mut resumed_samples = Vec::new();
    for (idx, msg) in &sent {
        let Message::AudioPacket { seq, data, .. } = msg else {
            panic!("not an audio packet");
        };
        assert_eq!(*seq, expected_seq);
        expected_seq = expected_seq.wrapping_add(1);
        let mut out = vec![0.0; FRAME * CHANNELS];
        assert_eq!(decoder.decode_float(data, &mut out, false).unwrap(), FRAME);
        if *idx >= 410 {
            resumed_samples.extend(out);
        }
    }
    let hz = frequency(&resumed_samples);
    assert!((hz - 440.0).abs() < 3.0, "resumed tone at {hz:.1} Hz");
}

#[test]
fn packets_are_numbered_and_only_the_first_silent_one_goes() {
    let mut p = Packets::default();
    let seq = |m: Option<Message>| match m {
        Some(Message::AudioPacket { seq, .. }) => Some(seq),
        _ => None,
    };
    assert_eq!(seq(p.next(&[1, 2, 3], 0)), Some(0));
    assert_eq!(seq(p.next(&[0xf4], 10_000)), Some(1), "silence begins");
    assert_eq!(seq(p.next(&[0xf4], 20_000)), None);
    assert_eq!(seq(p.next(&[0xf4, 1], 30_000)), None);
    assert_eq!(
        seq(p.next(&[1, 2, 3], 40_000)),
        Some(2),
        "no number skipped"
    );
}

#[test]
fn the_loss_the_encoder_is_told_is_bounded() {
    let mut e = Encoder::new().unwrap();
    e.set_loss(40).unwrap();
    assert_eq!(e.loss(), MAX_LOSS_PERCENT);
    e.set_loss(-3).unwrap();
    assert_eq!(e.loss(), 0);
    assert!(e.encode(&[0.0; 10]).is_err(), "a frame of the wrong length");
}

/// A link that keeps what it is sent.
struct Kept(mpsc::Sender<Message>);

impl Sink for Kept {
    fn send(&mut self, msg: &Message) -> std::io::Result<()> {
        self.0.send(msg.clone()).map_err(std::io::Error::other)
    }
}

fn link(hub: &Hub, device: &str) -> (u64, mpsc::Receiver<Message>) {
    let (tx, rx) = mpsc::channel();
    (hub.join(device, device, Box::new(Kept(tx))), rx)
}

fn next(rx: &mpsc::Receiver<Message>) -> Message {
    rx.recv_timeout(Duration::from_secs(2)).expect("a message")
}

#[test]
fn the_hub_sends_a_tone_as_it_is_made_to_the_device_chosen_only() {
    let hub = Hub::start("test", Source::Tone(440.0)).unwrap();
    let (tablet, from_tablet) = link(&hub, "tablet");
    let (phone, from_phone) = link(&hub, "phone");
    let nowhere = Message::AudioOwner {
        state: audio_owner::ELSEWHERE,
        name: String::new(),
    };
    assert_eq!(next(&from_tablet), nowhere);
    assert_eq!(next(&from_phone), nowhere);
    std::thread::sleep(Duration::from_millis(100));
    assert!(from_tablet.try_recv().is_err(), "no sound before a tap");
    // A tap on the tablet: it is told, starts, and gets packets numbered
    // one after another, 10 ms apart, at the pace they are made.
    hub.want(tablet, true);
    assert!(
        matches!(next(&from_tablet), Message::AudioOwner { state, .. } if state == audio_owner::HERE)
    );
    assert_eq!(next(&from_tablet), crate::start_message());
    let started = Instant::now();
    let mut last: Option<(u32, u64)> = None;
    for _ in 0..30 {
        let Message::AudioPacket {
            seq,
            captured_us,
            data,
        } = next(&from_tablet)
        else {
            panic!("not a packet");
        };
        assert!(data.len() > 2);
        if let Some((s, c)) = last {
            assert_eq!(seq, s.wrapping_add(1));
            assert_eq!(captured_us - c, u64::from(FRAME_US));
        }
        last = Some((seq, captured_us));
    }
    let took = started.elapsed();
    assert!(
        took > Duration::from_millis(200),
        "{took:?} for 300 ms of sound"
    );
    assert_eq!(
        next(&from_phone),
        Message::AudioOwner {
            state: audio_owner::ELSEWHERE,
            name: "tablet".into()
        }
    );
    assert!(from_phone.try_recv().is_err(), "the phone gets no sound");
    // A tap on the phone moves the sound: the tablet is told silence
    // begins, and the phone starts.
    hub.want(phone, true);
    let ended = std::iter::from_fn(|| from_tablet.recv_timeout(Duration::from_secs(1)).ok())
        .find(|m| matches!(m, Message::AudioPacket { data, .. } if data.len() <= 2));
    assert!(ended.is_some(), "the tablet is told the sound stops");
    assert!(
        matches!(next(&from_phone), Message::AudioOwner { state, .. } if state == audio_owner::HERE)
    );
    assert_eq!(next(&from_phone), crate::start_message());
    assert!(matches!(next(&from_phone), Message::AudioPacket { .. }));
    hub.leave(tablet);
    hub.leave(phone);
}

#[test]
fn the_computer_gives_the_sound_to_a_device_by_its_identity() {
    let hub = Hub::start("test", Source::Tone(440.0)).unwrap();
    let (_, from_speaker) = link(&hub, "speaker");
    assert!(matches!(next(&from_speaker), Message::AudioOwner { .. }));
    // As a tap on the speaker's page: it is told, starts, and plays.
    assert!(hub.want_device("speaker"));
    assert_eq!(
        next(&from_speaker),
        Message::AudioOwner {
            state: audio_owner::HERE,
            name: "speaker".into()
        }
    );
    assert_eq!(next(&from_speaker), crate::start_message());
    assert!(matches!(next(&from_speaker), Message::AudioPacket { .. }));
    // A device with no link that takes audio is said to have none.
    assert!(!hub.want_device("radio"));
}

#[test]
fn the_log_says_where_the_sound_is_and_on_which_device() {
    let mut route = crate::route::Route::default();
    route.join(1, "03d8-074a", "Pixel · Chrome");
    assert_eq!(crate::hub::whereabouts(&route, None), "plays nowhere");
    route.want(1, true);
    assert_eq!(
        crate::hub::whereabouts(&route, route.target()),
        "plays on Pixel · Chrome (03d8-074a)"
    );
    route.want(1, false);
    assert_eq!(
        crate::hub::whereabouts(&route, route.target()),
        "muted on Pixel · Chrome (03d8-074a)"
    );
    // Gone, it plays nowhere until it comes back.
    route.want(1, true);
    route.leave(1);
    assert_eq!(
        crate::hub::whereabouts(&route, route.target()),
        "plays nowhere"
    );
}

/// What sound files cost: `VITRAL_AUDIO_MEASURE` names raw files of 48
/// kHz stereo floats, separated by commas, such as GStreamer makes with
/// `filesrc location=IN ! decodebin ! audioconvert ! audioresample !
/// audio/x-raw,format=F32LE,rate=48000,channels=2 ! filesink location=OUT`.
/// Each line says the Opus rate, and what the stream costs with Vitral's
/// framing (message, length and encrypted record: 37 bytes a packet) and
/// with TCP and IPv4 headers (52 bytes more), in kbit/s.
#[test]
#[ignore = "measures the files named by VITRAL_AUDIO_MEASURE"]
fn measure_what_sound_files_cost() {
    let files = std::env::var("VITRAL_AUDIO_MEASURE").unwrap_or_default();
    for file in files.split(',').filter(|f| !f.is_empty()) {
        let bytes = std::fs::read(file).unwrap();
        let samples: Vec<f32> = bytes
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        let mut encoder = Encoder::new().unwrap();
        let mut numbered = Packets::default();
        let (mut coded, mut sent, mut opus) = (0usize, 0usize, 0usize);
        for frame in samples.chunks_exact(FRAME * CHANNELS) {
            let data = encoder.encode(frame).unwrap().to_vec();
            if let Some(Message::AudioPacket { data, .. }) = numbered.next(&data, 0) {
                sent += 1;
                opus += data.len();
            }
            coded += 1;
        }
        let seconds = coded as f64 / 100.0;
        let kbits = |extra: usize| (opus + sent * extra) as f64 * 8.0 / seconds / 1000.0;
        eprintln!(
            "{file}: {seconds:.1} s, {sent} of {coded} packets sent, Opus {:.1} kbit/s, \
             Vitral {:.1}, with TCP/IP {:.1}",
            kbits(0),
            kbits(37),
            kbits(37 + 52)
        );
    }
}

#[cfg(all(target_os = "linux", feature = "gstreamer"))]
#[test]
fn gstreamer_records_a_test_source_as_stereo_at_48_khz() {
    use crate::capture::{open, Capture};
    std::env::set_var(
        "VITRAL_AUDIO_SOURCE",
        "audiotestsrc is-live=true wave=sine freq=1000",
    );
    let capture: Box<dyn Capture> = match open(&Source::System) {
        Ok(c) => c,
        // A system without GStreamer's base plugins records nothing.
        Err(e) => {
            eprintln!("skipped: {e}");
            return;
        }
    };
    let mut capture = capture;
    let mut framer = crate::frames::Framer::default();
    let mut encoder = Encoder::new().unwrap();
    let (mut frames, mut samples) = (0, Vec::new());
    let started = Instant::now();
    while frames < 50 {
        // Taken as soon as recorded, however busy the machine running the
        // tests: what is recorded is tested here, not when it came.
        let chunk = capture.next().unwrap().unwrap();
        let now = chunk.at + crate::frames::duration(chunk.samples.len());
        framer.push(chunk, now);
        while let Some((frame, _)) = framer.pop(now) {
            assert!(encoder.encode(&frame).unwrap().len() > 2);
            samples.extend(frame);
            frames += 1;
        }
    }
    assert!(started.elapsed() > Duration::from_millis(350), "live");
    let hz = frequency(&samples[FRAME * CHANNELS * 5..]);
    assert!((hz - 1000.0).abs() < 10.0, "{hz:.1} Hz");
}
