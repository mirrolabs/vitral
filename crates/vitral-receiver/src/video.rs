// SPDX-License-Identifier: AGPL-3.0-only
//! Video layers: a decoder each, from the system's codecs (`vitral-video`:
//! GStreamer on Linux, hardware decoders first; Media Foundation on
//! Windows), whose pictures go to the receiver core. The core shows them
//! as the browser receiver does: with the next commit of their output,
//! clipped to it (a layer padded to a multiple of 16 goes past its right
//! and bottom), only in the tiles their mask names, and never while the
//! layer is hidden.
//!
//! A decoder that fails is started again, and the sender is asked for a
//! picture it can start from; after [`GIVE_UP`] failures in a row the layer
//! is left to what lies below it (the sender sends it exactly once it
//! stands still), rather than ask for key frames without end. A 4:4:4
//! layer is decoded in hardware only: if its decoder fails, this receiver
//! offers 4:2:0 only from then on and links again ([`Asked::Link420`]),
//! rather than decode it on the processor.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use vitral_proto::{caps, Chroma, Codec};
use vitral_receiver_core::Receiver;
use vitral_video::VideoError;

#[cfg(test)]
mod tests;

/// Failures in a row of a layer's decoder after which it is not started
/// again.
const GIVE_UP: u32 = 3;

/// Set once a 4:4:4 decoder failed: from then on, no 4:4:4 is offered.
static NO_444: AtomicBool = AtomicBool::new(false);

/// The video capability bits this receiver offers: the codecs this system
/// decodes ([`vitral_video::decoder_caps`]), without 4:4:4 once a 4:4:4
/// decoder failed.
pub(crate) fn caps() -> u32 {
    let offered = vitral_video::decoder_caps();
    if NO_444.load(Ordering::Relaxed) {
        offered & !caps::VIDEO_444
    } else {
        offered
    }
}

/// A 4:4:4 decoder failed: the next links offer 4:2:0 only.
pub(crate) fn give_up_444() {
    NO_444.store(true, Ordering::Relaxed);
}

/// What a decoder does with a layer's coded pictures.
pub(crate) trait Decode {
    /// Decodes one coded picture; the newest picture that came out, if any.
    fn decode(&mut self, keyframe: bool, data: &[u8]) -> Result<Option<&[u32]>, VideoError>;
    /// The newest picture that came out since, if any, without waiting.
    fn poll(&mut self) -> Result<Option<&[u32]>, VideoError>;
}

impl Decode for vitral_video::Decoder {
    fn decode(&mut self, keyframe: bool, data: &[u8]) -> Result<Option<&[u32]>, VideoError> {
        vitral_video::Decoder::decode(self, keyframe, data)
    }

    fn poll(&mut self) -> Result<Option<&[u32]>, VideoError> {
        vitral_video::Decoder::poll(self)
    }
}

/// Starts a decoder for a layer of a codec and chroma, of a size.
pub(crate) type Start = fn(Codec, Chroma, u32, u32) -> Result<Box<dyn Decode>, VideoError>;

/// The system's decoder, said in the log.
fn system_decoder(
    codec: Codec,
    chroma: Chroma,
    width: u32,
    height: u32,
) -> Result<Box<dyn Decode>, VideoError> {
    let decoder = vitral_video::Decoder::new(codec, chroma, width, height)?;
    eprintln!(
        "vitral-receiver: decoding {codec:?} video at {width}x{height}{} with {}",
        if chroma == Chroma::Yuv444 {
            " in 4:4:4"
        } else {
            ""
        },
        decoder.element()
    );
    Ok(Box::new(decoder))
}

/// What the session is to do for a video layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asked {
    /// Ask the sender for a key frame of this layer.
    KeyFrame(u32),
    /// A 4:4:4 decoder failed: link again, offering 4:2:0 only.
    Link420,
}

/// The video layers of a session.
pub(crate) struct Videos {
    layers: HashMap<u32, Layer>,
    start: Start,
}

impl Default for Videos {
    fn default() -> Self {
        Self::with_start(system_decoder)
    }
}

/// One video layer: its decoder, and whether it waits for a key frame.
struct Layer {
    codec: Codec,
    chroma: Chroma,
    width: u32,
    height: u32,
    decoder: Option<Box<dyn Decode>>,
    waits_for_key: bool,
    /// Failures in a row of its decoder.
    failures: u32,
}

impl Videos {
    /// No layers yet; each layer's decoder made by `start`.
    pub(crate) fn with_start(start: Start) -> Self {
        Self {
            layers: HashMap::new(),
            start,
        }
    }

    /// Layer `layer` was created: its decoder starts.
    pub(crate) fn created(
        &mut self,
        layer: u32,
        codec: Codec,
        chroma: Chroma,
        width: u32,
        height: u32,
    ) -> Option<Asked> {
        let mut l = Layer {
            codec,
            chroma,
            width,
            height,
            decoder: None,
            waits_for_key: true,
            failures: 0,
        };
        let asked = l.start(self.start);
        self.layers.insert(layer, l);
        asked
    }

    /// A coded picture of `layer`: decoded, and its picture handed to
    /// `receiver`. Says what to ask of the sender when the decoder failed.
    pub(crate) fn frame(
        &mut self,
        receiver: &mut Receiver,
        layer: u32,
        keyframe: bool,
        data: &[u8],
    ) -> Option<Asked> {
        let start = self.start;
        let l = self.layers.get_mut(&layer)?;
        if (l.waits_for_key && !keyframe) || l.failures >= GIVE_UP {
            return None;
        }
        if l.decoder.is_none() {
            if let Some(asked) = l.start(start) {
                return Some(asked);
            }
        }
        let decoder = l.decoder.as_mut()?;
        l.waits_for_key = false;
        match decoder.decode(keyframe, data) {
            Ok(Some(picture)) => {
                show(receiver, layer, picture);
                l.failures = 0;
                None
            }
            Ok(None) => None,
            Err(e) => l.failed(layer, &e),
        }
    }

    /// Hands `receiver` the pictures that came out of the decoders since,
    /// before a commit shows them. Says what to ask of the sender for the
    /// decoders that failed.
    pub(crate) fn poll(&mut self, receiver: &mut Receiver) -> Vec<Asked> {
        let mut asked = Vec::new();
        for (&layer, l) in &mut self.layers {
            let Some(decoder) = l.decoder.as_mut() else {
                continue;
            };
            match decoder.poll() {
                Ok(Some(picture)) => show(receiver, layer, picture),
                Ok(None) => {}
                Err(e) => asked.extend(l.failed(layer, &e)),
            }
        }
        asked
    }

    /// Layer `layer` was destroyed: its decoder stops.
    pub(crate) fn destroyed(&mut self, layer: u32) {
        self.layers.remove(&layer);
    }
}

/// Hands the picture of `layer` to `receiver`, unless the layer is hidden:
/// when it shows again, what lies below it shows until its next picture.
fn show(receiver: &mut Receiver, layer: u32, picture: &[u32]) {
    if receiver.video_hidden(layer) {
        return;
    }
    if let Err(e) = receiver.set_video_picture(layer, picture) {
        eprintln!("vitral-receiver: video layer {layer}: {e}");
    }
}

impl Layer {
    /// Starts its decoder with `start`. One that does not start counts as a
    /// failure; for a 4:4:4 layer, the link is to go on in 4:2:0.
    fn start(&mut self, start: Start) -> Option<Asked> {
        match start(self.codec, self.chroma, self.width, self.height) {
            Ok(decoder) => {
                self.decoder = Some(decoder);
                None
            }
            Err(e) => {
                eprintln!(
                    "vitral-receiver: no decoder for {:?} video: {e}",
                    self.codec
                );
                self.failures += 1;
                (self.chroma == Chroma::Yuv444).then_some(Asked::Link420)
            }
        }
    }

    /// Its decoder failed with `e`: it goes, to start again at the next key
    /// frame, which is asked for; not after [`GIVE_UP`] failures in a row.
    /// A 4:4:4 layer is not decoded again: the link is to go on in 4:2:0.
    fn failed(&mut self, layer: u32, e: &VideoError) -> Option<Asked> {
        self.decoder = None;
        self.waits_for_key = true;
        self.failures += 1;
        if self.chroma == Chroma::Yuv444 {
            eprintln!("vitral-receiver: video layer {layer}: {e}; 4:4:4 is not decoded");
            return Some(Asked::Link420);
        }
        if self.failures >= GIVE_UP {
            eprintln!(
                "vitral-receiver: video layer {layer}: {e}; {GIVE_UP} failures in a row: its {:?} video is not decoded",
                self.codec
            );
            return None;
        }
        eprintln!("vitral-receiver: video layer {layer}: {e}; starting again");
        Some(Asked::KeyFrame(layer))
    }
}
