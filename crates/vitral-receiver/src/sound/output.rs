// SPDX-License-Identifier: AGPL-3.0-only
//! Where the sound goes: the system's default output device, through
//! `cpal` (ALSA on Linux, which PipeWire and PulseAudio serve on a desktop;
//! WASAPI on Windows; Core Audio on macOS), or a stand-in that takes the
//! sound at a sound card's pace without one, for tests
//! (`VITRAL_AUDIO_OUTPUT`).

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig, SupportedStreamConfig};

use super::player::{Player, RATE};

/// The environment variable that replaces the output device: `null` takes
/// the sound and plays it nowhere, `file:PATH` writes it to `PATH` as raw
/// 48 kHz stereo 32-bit floats, little-endian.
pub const VARIABLE: &str = "VITRAL_AUDIO_OUTPUT";

/// An output device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    /// The system's default output device.
    System,
    /// No device: the sound is taken at its pace and played nowhere.
    Null,
    /// No device: the sound is written to a file.
    File(PathBuf),
}

/// An output open: the sound plays until it is dropped.
pub type Open = Box<dyn std::any::Any>;

impl Output {
    /// The output `VITRAL_AUDIO_OUTPUT` names, or the system's.
    pub fn from_env() -> Self {
        Self::parse(std::env::var(VARIABLE).ok().as_deref())
    }

    fn parse(value: Option<&str>) -> Self {
        match value {
            Some("null") => Self::Null,
            Some(v) if v.starts_with("file:") => Self::File(PathBuf::from(&v[5..])),
            _ => Self::System,
        }
    }

    /// Whether there is somewhere to play: for the system, an output device
    /// that says how it plays.
    pub fn exists(&self) -> bool {
        match self {
            Self::System => cpal::default_host()
                .default_output_device()
                .is_some_and(|d| d.default_output_config().is_ok()),
            Self::Null | Self::File(_) => true,
        }
    }

    /// Starts playing what `player` holds. Describes the device for the log.
    pub fn open(&self, player: Arc<Mutex<Player>>) -> Result<(Open, String), String> {
        match self {
            Self::System => system(player),
            Self::Null => Ok((paced(player, None)?, "no device (null)".into())),
            Self::File(path) => {
                let file = File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
                let out = BufWriter::new(file);
                Ok((paced(player, Some(out))?, format!("{}", path.display())))
            }
        }
    }
}

/// The default output device, at 48 kHz in stereo floats where it takes
/// them, else as it plays by default.
fn system(player: Arc<Mutex<Player>>) -> Result<(Open, String), String> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no output device")?;
    let supported = choose(&device)?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.config();
    let (channels, rate) = (usize::from(config.channels), config.sample_rate);
    let failed = |e: cpal::Error| eprintln!("vitral-receiver: audio output: {e}");
    let stream = match format {
        SampleFormat::F32 => device.build_output_stream::<f32, _, _>(
            config,
            move |out: &mut [f32], _| play(&player, out, channels, rate),
            failed,
            None,
        ),
        SampleFormat::I16 => {
            let mut scratch = Vec::new();
            device.build_output_stream::<i16, _, _>(
                config,
                move |out: &mut [i16], _| {
                    scratch.resize(out.len(), 0.0);
                    play(&player, &mut scratch, channels, rate);
                    for (o, s) in out.iter_mut().zip(&scratch) {
                        *o = (s.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16;
                    }
                },
                failed,
                None,
            )
        }
        other => return Err(format!("the output device takes {other} samples")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    let name = device
        .description()
        .map_or_else(|_| "the default device".into(), |d| d.to_string());
    Ok((
        Box::new(stream),
        format!("{name}, {rate} Hz, {channels} channels, {format}"),
    ))
}

/// Fills a buffer of the device; silence if the player is unusable.
fn play(player: &Mutex<Player>, out: &mut [f32], channels: usize, rate: u32) {
    match player.lock() {
        Ok(mut p) => p.fill(out, channels, rate),
        Err(_) => out.fill(0.0),
    }
}

/// The device's configuration closest to the sound's: floats, then 16-bit
/// integers, at 48 kHz, in stereo; else its default.
fn choose(device: &cpal::Device) -> Result<SupportedStreamConfig, String> {
    let ranges: Vec<_> = device
        .supported_output_configs()
        .map_err(|e| e.to_string())?
        .collect();
    for format in [SampleFormat::F32, SampleFormat::I16] {
        let fits = ranges.iter().filter(|r| {
            r.sample_format() == format
                && r.min_sample_rate() <= RATE
                && RATE <= r.max_sample_rate()
        });
        let best = fits.min_by_key(|r| (r.channels() != 2, r.channels()));
        if let Some(range) = best {
            return Ok((*range).with_sample_rate(RATE));
        }
    }
    device.default_output_config().map_err(|e| e.to_string())
}

/// A stand-in for a device: takes 10 ms of sound every 10 ms, at 48 kHz
/// in stereo, and writes it to `out` if given, until dropped.
fn paced(player: Arc<Mutex<Player>>, out: Option<BufWriter<File>>) -> Result<Open, String> {
    struct Stop(Arc<AtomicBool>);
    impl Drop for Stop {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    thread::Builder::new()
        .name("audio-stand-in".into())
        .spawn(move || {
            let mut out = out;
            let mut buffer = vec![0.0f32; RATE as usize / 100 * 2];
            let start = Instant::now();
            let mut periods = 0u32;
            while !stopped.load(Ordering::Relaxed) {
                play(&player, &mut buffer, 2, RATE);
                if let Some(file) = &mut out {
                    let bytes: Vec<u8> = buffer.iter().flat_map(|s| s.to_le_bytes()).collect();
                    if file.write_all(&bytes).and_then(|()| file.flush()).is_err() {
                        return;
                    }
                }
                periods += 1;
                let due = start + Duration::from_millis(10) * periods;
                thread::sleep(due.saturating_duration_since(Instant::now()));
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Box::new(Stop(stop)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variable_names_a_stand_in_or_the_system() {
        assert_eq!(Output::parse(None), Output::System);
        assert_eq!(Output::parse(Some("")), Output::System);
        assert_eq!(Output::parse(Some("null")), Output::Null);
        assert_eq!(
            Output::parse(Some("file:/tmp/a.raw")),
            Output::File("/tmp/a.raw".into())
        );
        assert!(Output::Null.exists());
    }
}
