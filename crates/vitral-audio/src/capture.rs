// SPDX-License-Identifier: AGPL-3.0-only
//! Where the sound comes from ([`Source`]): what the computer plays, as the
//! system records it (GStreamer on Linux, `gst`; WASAPI's loopback on
//! Windows, `wasapi`), or a tone made here, for tests and demonstrations
//! ([`tone`]).

use crate::frames::Chunk;
use crate::Result;

#[cfg(all(target_os = "linux", feature = "gstreamer"))]
mod gst;
pub mod tone;
#[cfg(windows)]
mod wasapi;

/// Where the sound comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// What the computer plays: on Linux, the monitor of the default
    /// output, or the GStreamer source that `VITRAL_AUDIO_SOURCE` describes
    /// (such as `audiotestsrc is-live=true wave=sine freq=440`); on
    /// Windows, the default output's loopback.
    System,
    /// A tone of this many hertz, made here at the pace of the clock.
    Tone(f32),
}

/// A recording.
pub trait Capture: Send {
    /// Waits for the next piece of sound; `None` once the recording ended.
    fn next(&mut self) -> Result<Option<Chunk>>;
    /// What is recorded, for the log.
    fn name(&self) -> String;
}

/// Starts recording `source`.
pub fn open(source: &Source) -> Result<Box<dyn Capture>> {
    match source {
        Source::Tone(hz) => Ok(Box::new(tone::Tone::new(*hz))),
        Source::System => system(),
    }
}

#[cfg(all(target_os = "linux", feature = "gstreamer"))]
fn system() -> Result<Box<dyn Capture>> {
    Ok(Box::new(gst::Gst::open(
        std::env::var("VITRAL_AUDIO_SOURCE").ok(),
    )?))
}

#[cfg(windows)]
fn system() -> Result<Box<dyn Capture>> {
    Ok(Box::new(wasapi::Loopback::open()?))
}

#[cfg(not(any(windows, all(target_os = "linux", feature = "gstreamer"))))]
fn system() -> Result<Box<dyn Capture>> {
    Err("this build records no sound on this system".into())
}
