// SPDX-License-Identifier: AGPL-3.0-only
//! What a Windows computer plays, recorded through WASAPI's loopback of the
//! default output ([`Loopback`]), in shared mode, converted by Windows to
//! 48 kHz stereo in floats. The `wasapi` crate makes the calls; this crate
//! makes none of its own.
//!
//! The recording runs in a thread of its own, which owns the system's
//! objects and hands the sound over: those objects stay in the thread that
//! made them. While nothing plays, the loopback gives nothing; the hub
//! codes silence in its place.
//!
//! Each packet is placed by the device's clock, not by when it was read:
//! WASAPI gives with it the device position of its first sample, and the
//! performance counter (the clock of [`Instant`] on Windows) when the device
//! recorded it, in units of 100 ns. The counter is tied to [`Instant`]
//! through the audio clock when it reports a non-zero counter, or from the
//! first timestamped packet when loopback returns `0` before audio flows; a
//! packet whose position does not follow the one before, or that WASAPI says
//! follows a break, is marked so ([`Clock`]).

use std::collections::VecDeque;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use wasapi::{BufferInfo, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};

use super::Capture;
use crate::frames::{duration, Chunk};
use crate::{Result, CHANNELS, RATE};

mod keepalive;

/// Minimum shared-mode loopback buffer duration (100 ms in 100 ns units),
/// large enough to absorb Windows's default 15.6 ms timer granularity and
/// scheduling jitter without overflowing the capture ring.
const BUFFER_HNS: i64 = 1_000_000;
/// Maximum wait on the WASAPI event handle before re-checking the capture
/// buffer, so drivers that miss a wakeup still drain well within
/// [`BUFFER_HNS`].
const EVENT_WAIT_MS: u32 = 25;
/// How often the loopback is polled when event-driven mode is unavailable.
const POLL: Duration = Duration::from_millis(5);
/// Maximum amount an inferred packet anchor may shift earlier toward a more
/// promptly read packet, ignoring implausible future timestamps.
const MAX_TIGHTEN: Duration = Duration::from_millis(100);

/// The loopback of the default output.
pub struct Loopback {
    chunks: mpsc::Receiver<Result<Chunk>>,
    name: String,
}

impl Loopback {
    pub fn open() -> Result<Self> {
        let (ready, started) = mpsc::channel::<Result<String>>();
        let (send, chunks) = mpsc::sync_channel(64);
        thread::Builder::new()
            .name("audio-loopback".into())
            .spawn(move || {
                let _pro_audio = vitral_win32::pro_audio::ProAudioGuard::enter();
                let mut opened = match open_client() {
                    Ok(opened) => opened,
                    Err(e) => {
                        let _ = ready.send(Err(e));
                        return;
                    }
                };
                let _ = ready.send(Ok(opened.name.clone()));
                loop {
                    let chunk = opened.read();
                    let failed = chunk.is_err();
                    if send.send(chunk).is_err() || failed {
                        return;
                    }
                }
            })?;
        let name = started
            .recv()
            .map_err(|_| "the recording thread stopped")??;
        Ok(Self { chunks, name })
    }
}

/// The objects of a recording, in the thread that made them.
/// Drop order stops the stream and keeps `event` alive until the audio client
/// is released.
struct Opened {
    capture: wasapi::AudioCaptureClient,
    client: wasapi::AudioClient,
    event: Option<wasapi::Handle>,
    keepalive: Option<keepalive::SilentRender>,
    name: String,
    bytes: VecDeque<u8>,
    clock: Clock,
    timer: vitral_win32::timer::HighResTimer,
}

impl Drop for Opened {
    fn drop(&mut self) {
        let _ = self.client.stop_stream();
    }
}

/// Places WASAPI's packets in time.
#[derive(Debug, Clone, Copy)]
struct Clock {
    /// The performance counter, in 100 ns, and the [`Instant`] it was then.
    /// `None` when `IAudioClock::GetPosition` reported `0` (or is unavailable,
    /// as in process loopback) until the first timestamped packet anchors it.
    anchor: Option<(u64, Instant)>,
    /// True when [`Self::anchor`] was inferred from a packet's read time
    /// rather than sampled directly from the audio clock.
    inferred: bool,
    /// The device position the next packet should start at.
    next: Option<u64>,
    /// Whether `BufferInfo::index` advances per frame. Endpoint loopback
    /// reports monotonic device positions, whereas Windows process loopback
    /// always reports `0` and signals gaps via QPC timestamps and flags.
    track_index: bool,
}

impl Clock {
    /// `counter`, the performance counter in units of 100 ns, was read at
    /// `instant`. A `0` counter leaves the clock unanchored until the first
    /// packet with a non-zero performance counter arrives.
    fn new(counter: u64, instant: Instant) -> Self {
        Self {
            anchor: (counter != 0).then_some((counter, instant)),
            inferred: false,
            next: None,
            track_index: true,
        }
    }

    /// A clock for Windows process loopback, where neither `IAudioClock` nor
    /// `BufferInfo::index` is populated and timing comes solely from packet
    /// QPC timestamps and discontinuity flags.
    fn unindexed() -> Self {
        Self {
            anchor: None,
            inferred: false,
            next: None,
            track_index: false,
        }
    }

    /// When the first sample of a packet of `frames` samples a channel,
    /// described by `info`, was recorded, and whether a break comes before
    /// it; `now` if WASAPI gave no time.
    fn place(&mut self, info: &BufferInfo, frames: u64, now: Instant) -> (Instant, bool) {
        let follows = !self.track_index || self.next.is_none_or(|next| next == info.index);
        let broke = info.flags.data_discontinuity || !follows;
        if self.track_index {
            self.next = Some(info.index + frames);
        }
        let length = duration(frames as usize * CHANNELS);
        let read = now.checked_sub(length).unwrap_or(now);
        if info.flags.timestamp_error || info.timestamp == 0 {
            return (read, broke);
        }
        let Some((counter, instant)) = self.anchor else {
            self.anchor = Some((info.timestamp, read));
            self.inferred = true;
            return (read, broke);
        };
        let ticks = |t: u64| Duration::from_nanos(t.saturating_mul(100));
        let at = if info.timestamp >= counter {
            instant + ticks(info.timestamp - counter)
        } else {
            let before = ticks(counter - info.timestamp);
            instant.checked_sub(before).unwrap_or(read)
        };
        if at > read {
            // An anchor taken from a late-polled first packet sits ahead of
            // promptly read packets; pull it earlier toward zero read delay,
            // while ignoring implausible future timestamps.
            if self.inferred && at.duration_since(read) <= MAX_TIGHTEN {
                self.anchor = Some((info.timestamp, read));
            }
            return (read, broke);
        }
        (at, broke)
    }
}

/// Shared-mode loopback configuration, converted by Windows to the target
/// format, with at least [`BUFFER_HNS`] of ring-buffer headroom.
fn loopback_mode(period_hns: i64, event_driven: bool) -> StreamMode {
    let buffer_duration_hns = period_hns.max(BUFFER_HNS);
    if event_driven {
        StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns,
        }
    } else {
        StreamMode::PollingShared {
            autoconvert: true,
            buffer_duration_hns,
        }
    }
}

/// Initializes a fresh shared-mode loopback client on `device` in either
/// event-driven or polling mode.
fn init_loopback(
    device: &wasapi::Device,
    format: &WaveFormat,
    event_driven: bool,
) -> Result<(wasapi::AudioClient, Option<wasapi::Handle>)> {
    let mut client = device.get_iaudioclient()?;
    let (period, _) = client.get_device_period()?;
    let mode = loopback_mode(period, event_driven);
    // Shared, converted by Windows to the format asked for; a render
    // device opened to capture is its loopback.
    client.initialize_client(format, Direction::Capture, mode, None)?;
    let event = if event_driven {
        Some(client.set_get_eventhandle()?)
    } else {
        None
    };
    Ok((client, event))
}

/// Initializes a Windows process-loopback client capturing all system audio
/// except this process tree (Windows 10 build 20348+ / Windows 11).
///
/// Process loopback taps the Windows software audio engine directly, avoiding
/// Intel SST / Realtek WaveRT hardware loopback discontinuities and surviving
/// output-device switches.
fn init_process_loopback(
    format: &WaveFormat,
    event_driven: bool,
) -> Result<(wasapi::AudioClient, Option<wasapi::Handle>)> {
    let mut client =
        wasapi::AudioClient::new_application_loopback_client(std::process::id(), false)?;
    let mode = loopback_mode(0, event_driven);
    client.initialize_client(format, Direction::Capture, mode, None)?;
    let event = if event_driven {
        Some(client.set_get_eventhandle()?)
    } else {
        None
    };
    Ok((client, event))
}

fn open_process_loopback(format: &WaveFormat) -> Result<Opened> {
    let (client, event) =
        init_process_loopback(format, true).or_else(|_| init_process_loopback(format, false))?;
    let capture = client.get_audiocaptureclient()?;
    client.start_stream()?;
    Ok(Opened {
        capture,
        client,
        event,
        keepalive: None,
        name: "system audio loopback".into(),
        bytes: VecDeque::new(),
        clock: Clock::unindexed(),
        timer: vitral_win32::timer::HighResTimer::new(),
    })
}

fn open_device_loopback(format: &WaveFormat) -> Result<Opened> {
    let device = DeviceEnumerator::new()?.get_default_device(Direction::Render)?;
    let name = device
        .get_friendlyname()
        .unwrap_or_else(|_| "the default output".into());
    // Keep the endpoint's shared-mode mixer continuously clocked with a
    // silent render stream so WaveRT drivers (e.g. Realtek) do not drop
    // loopback periods when falling back to hardware endpoint loopback.
    let keepalive = keepalive::SilentRender::open(&device, BUFFER_HNS).ok();
    // Prefer event-driven loopback so packets wake immediately regardless of
    // Windows's timer resolution; fall back to polling with the same 100 ms
    // buffer on drivers that reject event callbacks on loopback streams.
    let (client, event) =
        init_loopback(&device, format, true).or_else(|_| init_loopback(&device, format, false))?;
    let capture = client.get_audiocaptureclient()?;
    // The performance counter, as the audio clock reads it with the
    // device's position, and the instant it was read: midway between two.
    let audio_clock = client.get_audioclock()?;
    let before = Instant::now();
    let (_, counter) = audio_clock.get_position()?;
    let after = Instant::now();
    let clock = Clock::new(counter, before + (after - before) / 2);
    client.start_stream()?;
    Ok(Opened {
        capture,
        client,
        event,
        keepalive,
        name: format!("the loopback of {name}"),
        bytes: VecDeque::new(),
        clock,
        timer: vitral_win32::timer::HighResTimer::new(),
    })
}

fn open_client() -> Result<Opened> {
    wasapi::initialize_mta().ok()?;
    let format = WaveFormat::new(32, 32, SampleType::Float, RATE as usize, CHANNELS, None);
    open_process_loopback(&format).or_else(|_| open_device_loopback(&format))
}

impl Opened {
    /// The next sound the loopback holds, as soon as it holds some.
    fn read(&mut self) -> Result<Chunk> {
        loop {
            if let Some(keepalive) = &self.keepalive {
                keepalive.refill();
            }
            let info = self.capture.read_from_device_to_deque(&mut self.bytes)?;
            if !self.bytes.is_empty() {
                let raw = self.bytes.make_contiguous();
                let frames = (raw.len() / (4 * CHANNELS)) as u64;
                let samples: Vec<f32> = if info.flags.silent {
                    vec![0.0; frames as usize * CHANNELS]
                } else {
                    raw.chunks_exact(4)
                        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                        .collect()
                };
                self.bytes.clear();
                let (at, discontinuity) = self.clock.place(&info, frames, Instant::now());
                return Ok(Chunk {
                    at,
                    samples,
                    discontinuity,
                });
            }
            match &self.event {
                Some(event) => {
                    let _ = event.wait_for_event(EVENT_WAIT_MS);
                }
                None => self.timer.sleep(POLL),
            }
        }
    }
}

impl Capture for Loopback {
    fn next(&mut self) -> Result<Option<Chunk>> {
        match self.chunks.recv() {
            Ok(chunk) => chunk.map(Some),
            Err(_) => Ok(None),
        }
    }

    fn name(&self) -> String {
        self.name.clone()
    }
}

#[cfg(test)]
mod tests;
