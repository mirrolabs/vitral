// SPDX-License-Identifier: AGPL-3.0-only
//! What a Linux computer plays, recorded through GStreamer ([`Gst`]): the
//! monitor of the default output, which PulseAudio and PipeWire (through
//! its PulseAudio server) both offer as `@DEFAULT_MONITOR@`, converted to
//! 48 kHz stereo.

use std::time::{Duration, Instant};

use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;

use super::Capture;
use crate::frames::{duration, Chunk};
use crate::{Result, CHANNELS, RATE};

/// The default source: the monitor of the default output, with a short
/// buffer (20 ms) taken in pieces of 5 ms.
const MONITOR: &str = "pulsesrc device=@DEFAULT_MONITOR@ buffer-time=20000 latency-time=5000";
/// How long the pipeline has to start.
const START_WAIT: Duration = Duration::from_secs(3);

/// A GStreamer pipeline that records sound.
pub struct Gst {
    pipeline: gst::Pipeline,
    sink: gst_app::AppSink,
    name: String,
    /// When the pipeline started playing: its running time 0.
    started: Instant,
}

impl Gst {
    /// Records `source`, a GStreamer source's description, or by default
    /// the monitor of the default output.
    pub fn open(source: Option<String>) -> Result<Self> {
        gst::init()?;
        let (source, name) = match source {
            Some(source) => (source.clone(), format!("GStreamer's {source}")),
            None => {
                if gst::ElementFactory::find("pulsesrc").is_none() {
                    return Err("GStreamer has no pulsesrc (gstreamer1.0-pulseaudio)".into());
                }
                (
                    MONITOR.to_owned(),
                    "the monitor of the default output".to_owned(),
                )
            }
        };
        let description = format!(
            "{source} ! audioconvert ! audioresample \
             ! audio/x-raw,format=F32LE,layout=interleaved,rate={RATE},channels={CHANNELS} \
             ! appsink name=sink sync=false max-buffers=50 drop=true"
        );
        let pipeline = gst::parse::launch(&description)?
            .downcast::<gst::Pipeline>()
            .map_err(|_| "not a pipeline")?;
        let sink = pipeline
            .by_name("sink")
            .and_then(|s| s.downcast::<gst_app::AppSink>().ok())
            .ok_or("no appsink")?;
        let mut capture = Self {
            pipeline,
            sink,
            name,
            started: Instant::now(),
        };
        capture.pipeline.set_state(gst::State::Playing)?;
        let wait = gst::ClockTime::try_from(START_WAIT).ok();
        if capture.pipeline.state(wait).0.is_err() {
            return Err(capture
                .error()
                .unwrap_or_else(|| "the recording did not start".into())
                .into());
        }
        capture.started = Instant::now();
        Ok(capture)
    }

    /// The error the pipeline said, if it said one.
    fn error(&self) -> Option<String> {
        let bus = self.pipeline.bus()?;
        while let Some(msg) = bus.pop() {
            if let gst::MessageView::Error(e) = msg.view() {
                return Some(e.error().to_string());
            }
        }
        None
    }
}

impl Capture for Gst {
    fn next(&mut self) -> Result<Option<Chunk>> {
        loop {
            let wait = gst::ClockTime::try_from(Duration::from_millis(500)).ok();
            if let Some(sample) = self.sink.try_pull_sample(wait) {
                let Some(buffer) = sample.buffer() else {
                    continue;
                };
                let map = buffer.map_readable()?;
                let samples: Vec<f32> = map
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect();
                let at = match buffer.pts() {
                    Some(pts) => self.started + Duration::from_nanos(pts.nseconds()),
                    None => Instant::now() - duration(samples.len()),
                };
                return Ok(Some(Chunk {
                    discontinuity: buffer.flags().contains(gst::BufferFlags::DISCONT),
                    samples,
                    at,
                }));
            }
            if let Some(error) = self.error() {
                return Err(error.into());
            }
            if self.sink.is_eos() {
                return Ok(None);
            }
        }
    }

    fn name(&self) -> String {
        self.name.clone()
    }
}

impl Drop for Gst {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}
