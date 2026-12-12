// SPDX-License-Identifier: AGPL-3.0-only
//! Decoding through the system's GStreamer, for the native receiver.
//!
//! One pipeline per video layer:
//!
//! ```text
//! appsrc (coded) ! <parser> ! <decoder> ! videoconvert ! videoscale ! BGRx ! appsink
//! ```
//!
//! The decoder is the one chosen for the codec when this system's decoders
//! were tried ([`choice`]): a hardware one where one decodes, else one of
//! the processor. Pictures come out as `BGRx`, XRGB8888 in memory, at the
//! layer's size, which the stream's coded size equals (specification,
//! section 5.14); `videoscale` only guards against a stream that says
//! otherwise.

use std::time::Duration;

use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;
use vitral_proto::{Chroma, Codec};

use crate::{Decoding, VideoError};

pub(crate) mod choice;
mod probe;
#[cfg(test)]
mod tests;

/// How long the first picture may take, the decoder starting; and how long
/// a later one is waited for before the receiver goes on: a picture that
/// comes after is taken by [`Decoder::poll`] or with the next frame.
const FIRST_WAIT: Duration = Duration::from_secs(2);
const WAIT: Duration = Duration::from_millis(16);

/// The coded stream as the protocol carries it (specification, section
/// 5.14), and the parser that reads it.
fn stream(codec: Codec) -> (&'static str, &'static str) {
    match codec {
        Codec::H264 => (
            "video/x-h264,stream-format=byte-stream,alignment=au",
            "h264parse",
        ),
        Codec::Hevc => (
            "video/x-h265,stream-format=byte-stream,alignment=au",
            "h265parse",
        ),
        Codec::Av1 => (
            "video/x-av1,stream-format=obu-stream,alignment=tu",
            "av1parse",
        ),
        Codec::Vp9 => ("video/x-vp9", "vp9parse"),
    }
}

/// Settings of a decoder for pictures without delay: one in, one out.
fn settings(element: &str) -> &'static [(&'static str, &'static str)] {
    if element == "dav1ddec" {
        &[("max-frame-delay", "1")]
    } else if element.starts_with("avdec_") {
        // Frame threads hold pictures back, one per thread.
        &[("thread-type", "slice")]
    } else {
        &[]
    }
}

/// A decoder for one video layer.
pub struct Decoder {
    pipeline: gst::Pipeline,
    src: gst_app::AppSrc,
    sink: gst_app::AppSink,
    element: &'static str,
    width: u32,
    height: u32,
    /// A picture came out: the decoder has started.
    started: bool,
    /// Coded pictures given, for their time stamps.
    given: u64,
    /// The newest picture, XRGB8888 at the layer's size.
    picture: Vec<u32>,
}

impl Decoder {
    /// How this system decodes `codec`, if it does: its decoders are tried
    /// once, the first time any codec is asked about.
    pub fn decoding(codec: Codec) -> Option<Decoding> {
        choice::chosen(codec).map(|c| c.decoding)
    }

    /// True if this system decodes `codec`.
    pub fn available(codec: Codec) -> bool {
        Self::decoding(codec).is_some()
    }

    /// Starts a decoder for a layer of `codec`, `width` by `height`, whose
    /// stream samples colour as `chroma` says: a 4:4:4 one only with a
    /// hardware decoder that decodes 4:4:4, never on the processor.
    pub fn new(codec: Codec, chroma: Chroma, width: u32, height: u32) -> Result<Self, VideoError> {
        let chosen = choice::chosen(codec).ok_or(VideoError::Unavailable(codec))?;
        if chroma == Chroma::Yuv444 && !chosen.decoding.yuv444 {
            return Err(VideoError::Unavailable(codec));
        }
        Self::start(chosen.element, codec, width, height)
    }

    /// Starts `element` for a layer of `codec`, `width` by `height`.
    pub(crate) fn start(
        element: &'static str,
        codec: Codec,
        width: u32,
        height: u32,
    ) -> Result<Self, VideoError> {
        if width == 0 || height == 0 {
            return Err(VideoError::InvalidSize);
        }
        let error = |e: &dyn std::fmt::Display| VideoError::Codec(format!("{element}: {e}"));
        gst::init().map_err(|e| error(&e))?;
        let (caps, parser) = stream(codec);
        let description = format!(
            "appsrc name=src format=time is-live=true caps={caps} ! {parser} \
             ! {element} name=dec ! videoconvert ! videoscale \
             ! video/x-raw,format=BGRx,width={width},height={height} \
             ! appsink name=sink sync=false max-buffers=4 drop=true"
        );
        let pipeline = gst::parse::launch(&description)
            .map_err(|e| error(&e))?
            .downcast::<gst::Pipeline>()
            .map_err(|_| error(&"not a pipeline"))?;
        let by_name = |name: &str| {
            pipeline
                .by_name(name)
                .ok_or_else(|| error(&format!("no element {name}")))
        };
        let decoder = by_name("dec")?;
        for (property, value) in settings(element) {
            super::set_from_str(&decoder, property, value);
        }
        let src = by_name("src")?
            .downcast::<gst_app::AppSrc>()
            .map_err(|_| error(&"src is not an appsrc"))?;
        let sink = by_name("sink")?
            .downcast::<gst_app::AppSink>()
            .map_err(|_| error(&"sink is not an appsink"))?;
        pipeline
            .set_state(gst::State::Playing)
            .map_err(|e| error(&e))?;
        Ok(Self {
            pipeline,
            src,
            sink,
            element,
            width,
            height,
            started: false,
            given: 0,
            picture: Vec::new(),
        })
    }

    /// The system decoder in use, for logs.
    pub fn element(&self) -> &str {
        self.element
    }

    /// Gives the decoder one coded picture; returns the newest decoded
    /// picture that came out, if any, XRGB8888 at the layer's size. A
    /// decoder may give a picture a little late; it comes with
    /// [`Self::poll`] or the next call.
    pub fn decode(&mut self, keyframe: bool, data: &[u8]) -> Result<Option<&[u32]>, VideoError> {
        let mut buffer = gst::Buffer::from_slice(data.to_vec());
        {
            let b = buffer
                .get_mut()
                .ok_or_else(|| self.failure(&"a buffer shared"))?;
            // Time stamps a picture apart at 60 a second; only their order
            // counts.
            b.set_pts(gst::ClockTime::from_mseconds(self.given * 16));
            if !keyframe {
                b.set_flags(gst::BufferFlags::DELTA_UNIT);
            }
        }
        self.given += 1;
        self.src.push_buffer(buffer).map_err(|e| self.failure(&e))?;
        let wait = if self.started { WAIT } else { FIRST_WAIT };
        let taken = self.take(wait)?;
        if !taken {
            self.check_bus()?;
        }
        Ok(taken.then_some(self.picture.as_slice()))
    }

    /// The newest decoded picture that came out since the last call, if
    /// any, without waiting.
    pub fn poll(&mut self) -> Result<Option<&[u32]>, VideoError> {
        let taken = self.take(Duration::ZERO)?;
        Ok(taken.then_some(self.picture.as_slice()))
    }

    /// Takes the pictures that come out within `wait`, keeping the newest.
    fn take(&mut self, mut wait: Duration) -> Result<bool, VideoError> {
        let mut taken = false;
        while let Some(sample) = self
            .sink
            .try_pull_sample(gst::ClockTime::try_from(wait).ok())
        {
            self.copy(&sample)?;
            self.started = true;
            taken = true;
            wait = Duration::ZERO;
        }
        Ok(taken)
    }

    /// The pixels of a decoded sample, into [`Self::picture`].
    fn copy(&mut self, sample: &gst::Sample) -> Result<(), VideoError> {
        let buffer = sample
            .buffer()
            .ok_or_else(|| self.failure(&"an empty picture"))?;
        let map = buffer.map_readable().map_err(|e| self.failure(&e))?;
        let count = self.width as usize * self.height as usize;
        if map.len() < count * 4 {
            return Err(VideoError::WrongPictureSize);
        }
        self.picture.clear();
        self.picture.extend(
            map.chunks_exact(4)
                .take(count)
                .map(|p| u32::from_le_bytes([p[0], p[1], p[2], 0])),
        );
        Ok(())
    }

    /// The error the pipeline reported, if any.
    fn check_bus(&self) -> Result<(), VideoError> {
        let Some(bus) = self.pipeline.bus() else {
            return Ok(());
        };
        match bus.pop_filtered(&[gst::MessageType::Error]) {
            Some(msg) => match msg.view() {
                gst::MessageView::Error(e) => Err(self.failure(&e.error())),
                _ => Ok(()),
            },
            None => Ok(()),
        }
    }

    fn failure(&self, e: &dyn std::fmt::Display) -> VideoError {
        VideoError::Codec(format!("{}: {e}", self.element))
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}
