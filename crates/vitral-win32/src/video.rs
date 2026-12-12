// SPDX-License-Identifier: AGPL-3.0-only
//! Video through the system's encoders (Media Foundation): H.264, HEVC or
//! AV1 ([`Format`]); NV12 pictures in, a coded picture out for each (an
//! Annex B access unit, or an AV1 temporal unit), with low latency. The
//! graphics cards' encoders, and where allowed, the system's own that run
//! on the processor.
//!
//! Hardware encoders work asynchronously: they say when they want a picture
//! and when one is coded, through events, which are read here without
//! waiting longer than a picture should take.
//!
//! Decoding, for the native receiver, is in [`decode`].

mod cards;
pub mod decode;
mod format;
mod sample;
mod setup;
mod wait;

use std::mem::ManuallyDrop;
use std::time::{Duration, Instant};

use windows::core::Interface;
use windows::Win32::Media::MediaFoundation::{
    CODECAPI_AVEncVideoForceKeyFrame, ICodecAPI, IMFMediaEventGenerator, IMFSample, IMFShutdown,
    IMFTransform, METransformHaveOutput, METransformNeedInput, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
    MFT_MESSAGE_NOTIFY_END_OF_STREAM, MFT_MESSAGE_NOTIFY_END_STREAMING,
    MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_OUTPUT_DATA_BUFFER,
    MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
    MF_EVENT_FLAG_NO_WAIT, MF_E_NOTACCEPTING, MF_E_NO_EVENTS_AVAILABLE,
    MF_E_TRANSFORM_NEED_MORE_INPUT, MF_E_TRANSFORM_STREAM_CHANGE, MF_MT_MPEG_SEQUENCE_HEADER,
};
use windows::Win32::System::Variant::VARIANT;

pub use crate::coded::Format;
use crate::nv12::wanted;
pub use cards::encoders_of;

type Result<T> = std::result::Result<T, String>;

/// What the encoder is asked to produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub format: Format,
    /// Also the system's own encoders, on the processor, where no graphics
    /// card has one.
    pub software: bool,
    /// Picture size; both even.
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// Bits per second.
    pub bitrate: u32,
    /// The rate buffer, in pictures.
    pub buffer_pictures: u32,
}

/// One coded picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coded {
    /// A picture a decoder can start from.
    pub keyframe: bool,
    pub data: Vec<u8>,
}

/// How long the first picture may take, while the encoder starts.
const FIRST_WAIT: Duration = Duration::from_millis(500);
/// How long a picture may take afterwards.
const WAIT: Duration = Duration::from_millis(100);
/// The least space for one coded picture, for an encoder that does not
/// provide it: more where the encoder asks for more, or where the picture
/// itself is larger ([`Encoder::read_output_info`]). Given 4 MB whatever it
/// asked, Intel's encoder crashed at a higher bit rate for 2560 by 1600.
const OUTPUT_SPACE: usize = 4 << 20;

/// True if this system has an encoder of `format`, on a graphics card or,
/// if `software`, on the processor; or the one named by a part of its name
/// in `only`.
pub fn available(format: Format, software: bool, only: Option<&str>) -> bool {
    setup::encoders(format, software)
        .iter()
        .any(|a| wanted(&setup::name(a), only))
}

/// The names of this system's hardware video encoders, the preferred first.
pub fn names() -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for format in [Format::Av1, Format::Hevc, Format::H264] {
        for name in setup::encoders(format, false).iter().map(setup::name) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

/// A video encoder.
pub struct Encoder {
    transform: IMFTransform,
    events: Option<IMFMediaEventGenerator>,
    codec: Option<ICodecAPI>,
    name: String,
    settings: Settings,
    /// Space for one coded picture; `None` where the encoder provides it.
    space: Option<usize>,
    /// Reusable caller-owned output sample when the encoder does not provide one.
    output_sample: Option<IMFSample>,
    /// Reusable pool of resident input samples and masked NV12 cache.
    input_pool: sample::InputPool,
    /// High-resolution waitable timer (~0.5 ms) avoiding 15.6 ms sleep ticks.
    waiter: wait::Waiter,
    /// Smoothed async hardware encode latency in microseconds.
    encode_ema_us: u64,
    pictures: i64,
    /// Pictures the asynchronous encoder asked for and has not had.
    wanted: u32,
    /// Why the encoder asked for could not be used, if this one stands in.
    instead: Option<String>,
}

// SAFETY: the encoder's objects belong to COM's multithreaded apartment,
// which every thread that makes or uses them joins first (`join_com`), and
// `&mut self` lets one thread at a time use them.
unsafe impl Send for Encoder {}

fn failed(what: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |e| format!("{what}: {e}")
}

impl Encoder {
    /// The first of the system's encoders that takes `settings`,
    /// in the system's order; only the one named by a part of its name in
    /// `only`, if given.
    ///
    /// If none of those named starts, the others are tried, and the encoder
    /// says why ([`Encoder::instead`]): a video coded by another card is
    /// better than one sent uncoded.
    pub fn new(settings: Settings, only: Option<&str>) -> Result<Self> {
        setup::join_com();
        let _turn = crate::encoder_turn::take();
        let format = settings.format.name();
        let encoders = setup::encoders(settings.format, settings.software);
        let (chosen, others): (Vec<_>, Vec<_>) = encoders
            .into_iter()
            .map(|a| (setup::name(&a), a))
            .partition(|(name, _)| wanted(name, only));
        let mut why = match only {
            Some(part) => format!("no {format} encoder named \"{part}\" on this system"),
            None => format!("no {format} encoder on this system"),
        };
        for (name, activate) in &chosen {
            match Self::start(activate, settings, name.clone()) {
                Ok(encoder) => return Ok(encoder),
                Err(e) => why = format!("{name}: {e}"),
            }
        }
        for (name, activate) in &others {
            if let Ok(mut encoder) = Self::start(activate, settings, name.clone()) {
                encoder.instead = Some(why);
                return Ok(encoder);
            }
        }
        Err(why)
    }

    /// Why the encoder asked for could not be used, if this one stands in.
    pub fn instead(&self) -> Option<&str> {
        self.instead.as_deref()
    }

    fn start(
        activate: &windows::Win32::Media::MediaFoundation::IMFActivate,
        settings: Settings,
        name: String,
    ) -> Result<Self> {
        let (transform, is_async) = setup::open(activate, &settings)?;
        for message in [
            MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
            MFT_MESSAGE_NOTIFY_START_OF_STREAM,
        ] {
            // SAFETY: a notification with no parameter.
            unsafe { transform.ProcessMessage(message, 0) }.map_err(failed("starting"))?;
        }
        let mut encoder = Self {
            events: if is_async {
                transform.cast().ok()
            } else {
                None
            },
            codec: transform.cast().ok(),
            transform,
            name,
            settings,
            space: Some(OUTPUT_SPACE),
            output_sample: None,
            input_pool: sample::InputPool::default(),
            waiter: wait::Waiter::new(),
            encode_ema_us: 0,
            pictures: 0,
            wanted: 0,
            instead: None,
        };
        encoder.read_output_info()?;
        Ok(encoder)
    }

    /// Sets the bit rate of the running encoder, in bits per second: no new
    /// encoder and no key frame. Fails if the encoder does not take it.
    pub fn set_bitrate(&mut self, bitrate: u32) -> Result<()> {
        setup::join_com();
        let codec = self.codec.as_ref().ok_or("the encoder takes no settings")?;
        setup::set_bitrate(codec, bitrate)?;
        self.settings.bitrate = bitrate;
        Ok(())
    }

    /// The encoder in use, for logs.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Codes one NV12 picture of the configured size, as a key frame if
    /// asked. Returns the coded pictures ready: normally this one.
    pub fn encode(&mut self, nv12: &[u8], keyframe: bool) -> Result<Vec<Coded>> {
        setup::join_com();
        let duration = 10_000_000 / i64::from(self.settings.fps.max(1));
        let input = self
            .input_pool
            .picture(nv12, self.pictures * duration, duration)?;
        self.encode_sample(input, keyframe)
    }

    /// Converts one XRGB8888 picture directly into a pooled Media Foundation
    /// NV12 sample and codes it, returning the coded pictures and conversion time.
    pub fn encode_xrgb(
        &mut self,
        pixels: &[u32],
        keyframe: bool,
    ) -> Result<(Vec<Coded>, Duration)> {
        self.encode_xrgb_masked(pixels, keyframe, None)
    }

    /// Converts one XRGB8888 picture into NV12 using an optional active-tile
    /// skip mask and codes it.
    pub fn encode_xrgb_masked(
        &mut self,
        pixels: &[u32],
        keyframe: bool,
        mask: Option<crate::nv12::TileMask<'_>>,
    ) -> Result<(Vec<Coded>, Duration)> {
        setup::join_com();
        let duration = 10_000_000 / i64::from(self.settings.fps.max(1));
        let start = Instant::now();
        let input = self.input_pool.picture_xrgb_masked(
            pixels,
            (self.settings.width as usize, self.settings.height as usize),
            keyframe,
            mask,
            (self.pictures * duration, duration),
        )?;
        let converted = start.elapsed();
        Ok((self.encode_sample(input, keyframe)?, converted))
    }

    fn encode_sample(&mut self, input: IMFSample, keyframe: bool) -> Result<Vec<Coded>> {
        if keyframe || self.pictures == 0 {
            if let Some(codec) = &self.codec {
                // SAFETY: both pointers are to valid values for the call.
                let _ = unsafe {
                    codec.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &VARIANT::from(1u32))
                };
            }
        }
        let wait = if self.pictures == 0 { FIRST_WAIT } else { WAIT };
        self.pictures += 1;
        let mut coded = Vec::new();
        if self.events.is_some() {
            self.pump(&mut coded, wait, None, |e, _| e.wanted > 0)?;
            if keyframe {
                coded.clear();
            }
            if self.wanted == 0 {
                return Err(format!("{}: asks for no picture", self.name));
            }
            self.wanted -= 1;
            let encode_start = Instant::now();
            // SAFETY: the encoder asked for a picture; the sample is valid.
            unsafe { self.transform.ProcessInput(0, &input, 0) }.map_err(failed("a picture"))?;
            let before = coded.len();
            let hint = Some(self.encode_ema_us);
            self.pump(&mut coded, wait, hint, |_, c| c.len() > before)?;
            if coded.len() > before {
                let us = encode_start.elapsed().as_micros().min(u64::MAX as u128) as u64;
                self.encode_ema_us = wait::update_ema(self.encode_ema_us, us);
            }
        } else {
            // SAFETY: the sample is valid.
            let given = unsafe { self.transform.ProcessInput(0, &input, 0) };
            if given.as_ref().is_err_and(|e| e.code() == MF_E_NOTACCEPTING) {
                self.drain(&mut coded)?;
                // SAFETY: as above, now that the encoder gave its output.
                unsafe { self.transform.ProcessInput(0, &input, 0) }
                    .map_err(failed("a picture"))?;
            } else {
                given.map_err(failed("a picture"))?;
            }
            self.drain(&mut coded)?;
        }
        let format = self.settings.format;
        for frame in coded.iter_mut().filter(|f| f.keyframe) {
            if !format.has_headers(&frame.data) {
                let mut with_headers = format.headers(self.sequence_header());
                with_headers.extend_from_slice(&frame.data);
                frame.data = with_headers;
            }
        }
        Ok(coded)
    }

    /// Handles the asynchronous encoder's events until `done` or `wait`
    /// passes: a request for a picture is counted, a coded one is taken.
    fn pump(
        &mut self,
        coded: &mut Vec<Coded>,
        wait: Duration,
        hint_ema_us: Option<u64>,
        done: impl Fn(&Self, &[Coded]) -> bool,
    ) -> Result<()> {
        let deadline = Instant::now() + wait;
        let mut first_wait = true;
        while !done(self, coded) {
            match self.next_event()? {
                Some(t) if t == METransformNeedInput.0 as u32 => self.wanted += 1,
                Some(t) if t == METransformHaveOutput.0 as u32 => coded.extend(self.output()?),
                Some(_) => {}
                None => {
                    let now = Instant::now();
                    if now >= deadline {
                        break;
                    }
                    let remaining = deadline.saturating_duration_since(now);
                    if first_wait {
                        first_wait = false;
                        if let Some(delay) =
                            hint_ema_us.and_then(|ema| wait::initial_wait(ema, remaining))
                        {
                            self.waiter.wait_for(delay);
                            continue;
                        }
                    }
                    self.waiter.wait_brief();
                }
            }
        }
        Ok(())
    }

    /// The asynchronous encoder's next event, without waiting.
    fn next_event(&self) -> Result<Option<u32>> {
        let Some(events) = &self.events else {
            return Ok(None);
        };
        // SAFETY: asks for an event, returning at once if there is none.
        match unsafe { events.GetEvent(MF_EVENT_FLAG_NO_WAIT) } {
            // SAFETY: reads the type of a valid event.
            Ok(event) => Ok(unsafe { event.GetType() }.ok()),
            Err(e) if e.code() == MF_E_NO_EVENTS_AVAILABLE => Ok(None),
            Err(e) => Err(failed("an event")(e)),
        }
    }

    /// Takes every coded picture the synchronous encoder has.
    fn drain(&mut self, coded: &mut Vec<Coded>) -> Result<()> {
        for _ in 0..8 {
            match self.output()? {
                Some(frame) => coded.push(frame),
                None => break,
            }
        }
        Ok(())
    }

    /// One coded picture, if the encoder has one.
    fn output(&mut self) -> Result<Option<Coded>> {
        let space = self
            .space
            .map(|bytes| {
                self.output_sample
                    .take()
                    .filter(|cached| sample::reset(cached).is_ok())
                    .map_or_else(|| sample::space(bytes), Ok)
            })
            .transpose()?;
        let mut buffers = [MFT_OUTPUT_DATA_BUFFER {
            dwStreamID: 0,
            pSample: ManuallyDrop::new(space),
            dwStatus: 0,
            pEvents: ManuallyDrop::new(None),
        }];
        let mut status = 0u32;
        // SAFETY: one output buffer for stream 0, with a sample of enough
        // space unless the encoder provides its own; `status` is a local.
        let result = unsafe { self.transform.ProcessOutput(0, &mut buffers, &mut status) };
        // SAFETY: the sample is taken out once, and dropped with its owner.
        let sample = unsafe { ManuallyDrop::take(&mut buffers[0].pSample) };
        // SAFETY: as above, for the events the encoder may have attached.
        drop(unsafe { ManuallyDrop::take(&mut buffers[0].pEvents) });
        let outcome = match result {
            Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(None),
            Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                self.renegotiate()?;
                return Ok(None);
            }
            Err(e) => Err(failed("a coded picture")(e)),
            Ok(()) => {
                let Some(sample) = sample.as_ref() else {
                    return Ok(None);
                };
                let (clean, data) = sample::coded(sample)?;
                let keyframe = clean || self.settings.format.starts(&data);
                Ok((!data.is_empty()).then_some(Coded { keyframe, data }))
            }
        };
        if self.space.is_some() {
            self.output_sample = sample;
        }
        outcome
    }

    /// Takes the output type the encoder now offers.
    fn renegotiate(&mut self) -> Result<()> {
        // SAFETY: asks for the first output type offered on stream 0.
        let offered = unsafe { self.transform.GetOutputAvailableType(0, 0) }
            .map_err(failed("a new output"))?;
        // SAFETY: sets a type the encoder itself offered.
        unsafe { self.transform.SetOutputType(0, &offered, 0) }.map_err(failed("a new output"))?;
        self.read_output_info()
    }

    fn read_output_info(&mut self) -> Result<()> {
        // SAFETY: asks about output stream 0.
        let info =
            unsafe { self.transform.GetOutputStreamInfo(0) }.map_err(failed("the output"))?;
        let own =
            (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32;
        // As much as the encoder asks for, and room for the picture itself
        // in NV12, as the least.
        let picture = self.settings.width as usize * self.settings.height as usize * 3 / 2;
        self.space = (info.dwFlags & own == 0)
            .then(|| (info.cbSize as usize).max(picture).max(OUTPUT_SPACE));
        self.output_sample = None;
        Ok(())
    }

    /// What a decoder needs before a key frame, as the current output type
    /// says it: the parameter sets in Annex B, or AV1's sequence header; or
    /// nothing if the encoder does not say it.
    fn sequence_header(&self) -> Vec<u8> {
        // SAFETY: asks for the current type of output stream 0.
        let Ok(output) = (unsafe { self.transform.GetOutputCurrentType(0) }) else {
            return Vec::new();
        };
        // SAFETY: reads the size of one value of the type's attributes.
        let Ok(size) = (unsafe { output.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER) }) else {
            return Vec::new();
        };
        let mut header = vec![0; size as usize];
        // SAFETY: `header` has the size the encoder gave for the value.
        match unsafe { output.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut header, None) } {
            Ok(()) => header,
            Err(_) => Vec::new(),
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        setup::join_com();
        let _turn = crate::encoder_turn::take();
        for message in [
            MFT_MESSAGE_NOTIFY_END_OF_STREAM,
            MFT_MESSAGE_NOTIFY_END_STREAMING,
        ] {
            // SAFETY: a notification with no parameter.
            let _ = unsafe { self.transform.ProcessMessage(message, 0) };
        }
        if let Ok(shutdown) = self.transform.cast::<IMFShutdown>() {
            // SAFETY: an asynchronous encoder is shut down once, when done.
            let _ = unsafe { shutdown.Shutdown() };
        }
    }
}
