// SPDX-License-Identifier: AGPL-3.0-only
//! `--stress-video`: works the system's video encoders the ways the sender
//! does, one step at a time, to find what makes one fail or stop the
//! program. Each step is said before it is taken, so the last line written
//! before the program stopped names the step that stopped it. The encoder
//! may be chosen as for the sender, with `VITRAL_VIDEO_ENCODER`.

use std::sync::mpsc;
use std::thread;
use std::time::Instant;

use vitral_proto::Codec;
use vitral_sender::Result;
use vitral_video::{Acceleration, Encoder, EncoderConfig};

/// Sizes of video areas the sender has coded: a tablet's whole screen,
/// areas found on it, and sizes not a multiple of 16.
const SIZES: [(u32, u32); 6] = [
    (1280, 720),
    (1792, 1024),
    (2560, 1408),
    (2560, 1600),
    (1366, 768),
    (1002, 562),
];
/// Bit rates set on a running encoder, in turn, as a link crowds and clears.
const RATES: [u32; 6] = [
    40_000_000, 2_000_000, 30_000_000, 500_000, 25_000_000, 12_000_000,
];

/// The pictures a step codes.
const PICTURES: u32 = 30;

struct Log {
    started: Instant,
}

impl Log {
    fn say(&self, what: &str) {
        eprintln!(
            "stress {:>7.3}: {what}",
            self.started.elapsed().as_secs_f64()
        );
    }
}

/// Works every codec this system codes through every step.
pub fn video() -> Result<()> {
    let log = Log {
        started: Instant::now(),
    };
    let codecs: Vec<Codec> = [Codec::H264, Codec::Hevc, Codec::Av1]
        .into_iter()
        .filter(|&c| Encoder::available(c, Acceleration::HardwareOnly))
        .collect();
    log.say(&format!("codecs: {codecs:?}"));
    let mut failed = 0;
    for codec in codecs {
        for (name, step) in STEPS {
            log.say(&format!("{codec:?}: {name}: begins"));
            match step(codec, &log) {
                Ok(()) => log.say(&format!("{codec:?}: {name}: done")),
                Err(e) => {
                    failed += 1;
                    log.say(&format!("{codec:?}: {name}: failed: {e}"));
                }
            }
        }
    }
    log.say(&format!("every step taken, {failed} failed"));
    Ok(())
}

type Step = fn(Codec, &Log) -> Result<()>;

const STEPS: [(&str, Step); 8] = [
    ("made at once", made_at_once),
    ("sizes", sizes),
    ("rates", rates),
    ("key frames", key_frames),
    ("dropped while busy", dropped_while_busy),
    ("replaced", replaced),
    ("two at once", two_at_once),
    ("areas that change", areas_that_change),
];

fn config(codec: Codec, (w, h): (u32, u32)) -> EncoderConfig {
    EncoderConfig::new(codec, w, h, 60, Acceleration::HardwareOnly)
}

fn start(codec: Codec, size: (u32, u32), log: &Log) -> Result<Encoder> {
    log.say(&format!("start {}x{}", size.0, size.1));
    let encoder = Encoder::new(config(codec, size))?;
    log.say(&format!("started {}", encoder.element()));
    Ok(encoder)
}

/// Codes `pictures` pictures from `first`, a key frame every `key`th if
/// given; with `rates`, sets the next of [`RATES`] every tenth.
fn code(
    encoder: &mut Encoder,
    first: u32,
    pictures: u32,
    key: Option<u32>,
    rates: bool,
    log: &Log,
) -> Result<()> {
    let (w, h) = (encoder.config().width, encoder.config().height);
    let mut bytes = 0;
    for n in first..first + pictures {
        if rates && n % 10 == 9 {
            let rate = RATES[(n / 10) as usize % RATES.len()];
            log.say(&format!("set the bit rate to {} kbit/s", rate / 1000));
            if let Err(e) = encoder.set_bitrate(rate) {
                log.say(&format!("the bit rate was not set: {e}"));
            }
        }
        let keyframe = n == 0 || key.is_some_and(|k| n % k == 0);
        if keyframe {
            log.say(&format!("picture {n}, a key frame"));
        }
        let coded = encoder.encode(&picture(w, h, n), keyframe)?;
        bytes += coded.iter().map(|c| c.data.len()).sum::<usize>();
        if n % 10 == 0 {
            log.say(&format!("picture {n} of {w}x{h}, {bytes} bytes so far"));
        }
    }
    Ok(())
}

/// Encoders made and ended on four threads at once, as the sender's
/// check of which encoders work ran beside a video's encoder starting:
/// Intel's stopped the program so.
fn made_at_once(codec: Codec, log: &Log) -> Result<()> {
    let started = log.started;
    let threads: Vec<_> = (0..4)
        .map(|n| {
            thread::spawn(move || -> std::result::Result<(), String> {
                let log = Log { started };
                for round in 0..5 {
                    let size = SIZES[(n + round) % SIZES.len()];
                    let mut encoder = start(codec, size, &log).map_err(|e| e.to_string())?;
                    code(&mut encoder, 0, 2, None, false, &log).map_err(|e| e.to_string())?;
                    log.say("drop");
                }
                Ok(())
            })
        })
        .collect();
    for thread in threads {
        thread.join().map_err(|_| "a thread stopped")??;
    }
    Ok(())
}

fn sizes(codec: Codec, log: &Log) -> Result<()> {
    for size in SIZES {
        let mut encoder = start(codec, size, log)?;
        code(&mut encoder, 0, PICTURES, None, false, log)?;
        log.say("drop");
        drop(encoder);
    }
    Ok(())
}

fn rates(codec: Codec, log: &Log) -> Result<()> {
    for size in [(1792, 1024), (2560, 1600)] {
        let mut encoder = start(codec, size, log)?;
        code(&mut encoder, 0, PICTURES * 4, None, true, log)?;
        log.say("drop");
    }
    Ok(())
}

fn key_frames(codec: Codec, log: &Log) -> Result<()> {
    let mut encoder = start(codec, (2560, 1600), log)?;
    code(&mut encoder, 0, PICTURES * 2, Some(2), false, log)?;
    log.say("drop");
    Ok(())
}

/// Encoders dropped right after a picture, with work still pending.
fn dropped_while_busy(codec: Codec, log: &Log) -> Result<()> {
    for round in 0..20 {
        let size = SIZES[round % SIZES.len()];
        let mut encoder = start(codec, size, log)?;
        encoder.set_bitrate(40_000_000)?;
        code(&mut encoder, 0, 2, None, false, log)?;
        log.say("drop at once");
    }
    Ok(())
}

/// As the sender replaces a layer's encoder: the new one starts in a thread
/// of its own while the old one codes, then the old one is dropped.
fn replaced(codec: Codec, log: &Log) -> Result<()> {
    let mut old = start(codec, (1792, 1024), log)?;
    code(&mut old, 0, 10, None, false, log)?;
    for size in [(2560, 1600), (1792, 1024), (2560, 1408)] {
        log.say(&format!("start {}x{} in another thread", size.0, size.1));
        let (sent, ready) = mpsc::channel();
        let starting = thread::spawn(move || {
            let _ = sent.send(Encoder::new(config(codec, size)).map_err(|e| e.to_string()));
        });
        code(&mut old, 10, 10, None, false, log)?;
        let new = ready.recv().map_err(|_| "the thread ended")??;
        let _ = starting.join();
        log.say("drop the old encoder");
        drop(std::mem::replace(&mut old, new));
        code(&mut old, 0, PICTURES, None, false, log)?;
    }
    Ok(())
}

/// Two devices at once, each with its own encoder, in threads of their own,
/// with bit rates that change.
fn two_at_once(codec: Codec, log: &Log) -> Result<()> {
    let started = log.started;
    let threads: Vec<_> = [(2560, 1600), (2340, 1080)]
        .into_iter()
        .map(|size| {
            thread::spawn(move || -> std::result::Result<(), String> {
                let log = Log { started };
                let mut encoder = start(codec, size, &log).map_err(|e| e.to_string())?;
                code(&mut encoder, 0, PICTURES * 6, None, true, &log).map_err(|e| e.to_string())
            })
        })
        .collect();
    for thread in threads {
        thread.join().map_err(|_| "a thread stopped")??;
    }
    Ok(())
}

/// A video area that grows and shrinks, a new encoder each time.
fn areas_that_change(codec: Codec, log: &Log) -> Result<()> {
    let mut n = 0;
    for size in SIZES.iter().chain(SIZES.iter().rev()) {
        let mut encoder = start(codec, *size, log)?;
        code(&mut encoder, n, 15, Some(7), true, log)?;
        n += 15;
        log.say("drop");
    }
    Ok(())
}

/// A picture of lines of "text" that scroll with `n`, over a gradient, with
/// a little noise: much of it changes every picture, as text that scrolls.
fn picture(w: u32, h: u32, n: u32) -> Vec<u32> {
    let mut seed = n.wrapping_mul(2_654_435_761) | 1;
    (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let row = y + n * 6;
            let text = row % 18 < 11 && (x * 7 + row * 3) % 13 < 6;
            let noise = seed & 0x0f;
            if text {
                0x20_20_20 + noise * 0x01_01_01
            } else {
                let shade = (x * 255 / w.max(1)) & 0xff;
                (shade << 16) | (((y * 255 / h.max(1)) & 0xff) << 8) | (0xc0 + noise)
            }
        })
        .collect()
}
