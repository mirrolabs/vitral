// SPDX-License-Identifier: AGPL-3.0-only
//! Video through the system's decoders (Media Foundation): an H.264 or HEVC
//! Annex B access unit, an AV1 temporal unit or a VP9 frame in ([`Coding`]),
//! NV12 pictures out, at the coded size ([`Frame`]); [`crate::decoded`]
//! turns them into pictures to show.
//!
//! The decoders used are those that work synchronously: Windows' own for
//! H.264, and those of its extensions for HEVC, AV1 and VP9 where they are
//! installed. Given no graphics device, they decode on the processor, into
//! memory.

mod open;

use std::mem::ManuallyDrop;
use std::sync::OnceLock;

use windows::Win32::Media::MediaFoundation::{
    IMFActivate, IMFTransform, MFT_MESSAGE_COMMAND_FLUSH, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
    MFT_MESSAGE_NOTIFY_END_STREAMING, MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_OUTPUT_DATA_BUFFER,
    MF_E_NOTACCEPTING, MF_E_TRANSFORM_NEED_MORE_INPUT, MF_E_TRANSFORM_STREAM_CHANGE,
};

pub use crate::decoded::Frame;
use crate::video::{sample, setup};

type Result<T> = std::result::Result<T, String>;

fn failed(what: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |e| format!("{what}: {e}")
}

/// A coded video stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coding {
    H264,
    Hevc,
    Av1,
    Vp9,
}

impl Coding {
    /// The name in logs and messages.
    pub fn name(self) -> &'static str {
        match self {
            Coding::H264 => "H.264",
            Coding::Hevc => "HEVC",
            Coding::Av1 => "AV1",
            Coding::Vp9 => "VP9",
        }
    }
}

/// The time a picture takes, in 100 ns units: a sixtieth of a second. Only
/// the order of the pictures counts.
const PICTURE: i64 = 10_000_000 / 60;
/// The most pictures taken out after one in: a decoder gives one, or two
/// while it catches up.
const MOST_OUT: usize = 8;

/// True if this system has a decoder of `coding` that takes the stream and
/// gives NV12: one is set up, once for each coding, then remembered.
pub fn available(coding: Coding) -> bool {
    static TRIED: [OnceLock<bool>; 4] = [
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
    ];
    *TRIED[coding as usize].get_or_init(|| Decoder::new(coding, 1280, 720).is_ok())
}

/// A video decoder.
pub struct Decoder {
    transform: IMFTransform,
    activate: IMFActivate,
    name: String,
    /// The picture's size, for a decoder that does not say its own.
    width: u32,
    height: u32,
    layout: open::Layout,
    /// Coded pictures given, for their times.
    given: i64,
}

// SAFETY: the decoder's objects belong to COM's multithreaded apartment,
// which every thread that makes or uses them joins first (`join_com`), and
// `&mut self` lets one thread at a time use them.
unsafe impl Send for Decoder {}

/// What one try at taking a picture out gave.
enum Step {
    Picture(Frame),
    /// The output changed, or the decoder gave nothing: try again.
    Again,
    /// The decoder needs more of the stream.
    Wanting,
}

impl Decoder {
    /// The first of the system's decoders of `coding` that takes a stream
    /// of `width` by `height` and gives NV12, in the system's order.
    pub fn new(coding: Coding, width: u32, height: u32) -> Result<Self> {
        setup::join_com();
        let mut why = format!("no {} decoder on this system", coding.name());
        for activate in open::decoders(coding) {
            let name = setup::name(&activate);
            match Self::start(&activate, coding, width, height) {
                Ok((transform, layout)) => {
                    return Ok(Self {
                        transform,
                        activate,
                        name,
                        width,
                        height,
                        layout,
                        given: 0,
                    })
                }
                Err(e) => {
                    open::shut(&activate);
                    why = format!("{name}: {e}");
                }
            }
        }
        Err(why)
    }

    fn start(
        activate: &IMFActivate,
        coding: Coding,
        width: u32,
        height: u32,
    ) -> Result<(IMFTransform, open::Layout)> {
        let transform = open::open(activate, coding, width, height)?;
        let layout = open::choose_output(&transform, width, height)?;
        for message in [
            MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
            MFT_MESSAGE_NOTIFY_START_OF_STREAM,
        ] {
            // SAFETY: a notification with no parameter.
            unsafe { transform.ProcessMessage(message, 0) }.map_err(failed("starting"))?;
        }
        Ok((transform, layout))
    }

    /// The decoder in use, for logs.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Gives the decoder one coded picture, marked as one it can start from
    /// if `keyframe`; returns the newest decoded picture that came out, if
    /// any. A decoder may give a picture a coded picture or two late.
    pub fn decode(&mut self, data: &[u8], keyframe: bool) -> Result<Option<Frame>> {
        setup::join_com();
        let mut newest = None;
        if data.is_empty() {
            self.drain(&mut newest)?;
            return Ok(newest);
        }
        let input = sample::picture(data, self.given * PICTURE, PICTURE)?;
        if keyframe {
            sample::set_clean(&input)?;
        }
        self.given += 1;
        // SAFETY: the sample is valid.
        let given = unsafe { self.transform.ProcessInput(0, &input, 0) };
        if given.as_ref().is_err_and(|e| e.code() == MF_E_NOTACCEPTING) {
            self.drain(&mut newest)?;
            // SAFETY: as above, now that the decoder gave its output.
            unsafe { self.transform.ProcessInput(0, &input, 0) }
                .map_err(failed("a coded picture"))?;
        } else {
            given.map_err(failed("a coded picture"))?;
        }
        self.drain(&mut newest)?;
        Ok(newest)
    }

    /// Takes every picture the decoder has, keeping the newest.
    fn drain(&mut self, newest: &mut Option<Frame>) -> Result<()> {
        for _ in 0..MOST_OUT {
            match self.output()? {
                Step::Picture(frame) => *newest = Some(frame),
                Step::Again => {}
                Step::Wanting => break,
            }
        }
        Ok(())
    }

    /// One try at taking a decoded picture out.
    fn output(&mut self) -> Result<Step> {
        let space = match self.layout.space {
            None => None,
            Some(bytes) => Some(sample::space(bytes)?),
        };
        let mut buffers = [MFT_OUTPUT_DATA_BUFFER {
            dwStreamID: 0,
            pSample: ManuallyDrop::new(space),
            dwStatus: 0,
            pEvents: ManuallyDrop::new(None),
        }];
        let mut status = 0u32;
        // SAFETY: one output buffer for stream 0, with a sample of enough
        // space unless the decoder provides its own; `status` is a local.
        let result = unsafe { self.transform.ProcessOutput(0, &mut buffers, &mut status) };
        // SAFETY: the sample is taken out once, and dropped with its owner.
        let sample = unsafe { ManuallyDrop::take(&mut buffers[0].pSample) };
        // SAFETY: as above, for the events the decoder may have attached.
        drop(unsafe { ManuallyDrop::take(&mut buffers[0].pEvents) });
        match result {
            Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(Step::Wanting),
            Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                // The coded size is known now, or changed: the output is
                // set again for it.
                self.layout = open::choose_output(&self.transform, self.width, self.height)?;
                Ok(Step::Again)
            }
            Err(e) => Err(failed("a decoded picture")(e)),
            Ok(()) => {
                let Some(sample) = sample else {
                    return Ok(Step::Again);
                };
                let (data, rows) = sample::contents(&sample)?;
                let layout = self.layout;
                // A buffer of rows comes without their padding; one in a
                // line keeps the stride the type says.
                let stride = match (rows, layout.stride) {
                    (false, Some(stride)) => stride,
                    _ => layout.width,
                };
                Ok(Step::Picture(Frame {
                    data,
                    stride,
                    width: layout.width,
                    height: layout.height,
                }))
            }
        }
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        setup::join_com();
        for message in [MFT_MESSAGE_COMMAND_FLUSH, MFT_MESSAGE_NOTIFY_END_STREAMING] {
            // SAFETY: a command or notification with no parameter.
            let _ = unsafe { self.transform.ProcessMessage(message, 0) };
        }
        open::shut(&self.activate);
    }
}
