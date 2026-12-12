// SPDX-License-Identifier: AGPL-3.0-only
//! Errors caused by a message the receiver cannot accept.

use std::fmt;

use vitral_codec::CodecError;

/// Why the receiver refused a message from the sender, or a call from the
/// application.
///
/// An error from [`crate::Receiver::handle`] is a protocol violation: the
/// application should close the link. Calls such as
/// [`crate::Receiver::set_video_picture`] use the same type for invalid
/// arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReceiverError {
    /// The sender speaks another protocol version.
    UnsupportedVersion(u16),
    /// The peer did not announce itself as a sender.
    UnexpectedRole,
    /// No output has this identifier.
    UnknownOutput(u16),
    /// No layer has this identifier.
    UnknownLayer(u32),
    /// A layer with this identifier already exists.
    LayerExists(u32),
    /// A rectangle, copy destination or picture does not fit the layer.
    OutOfBounds,
    /// A message would exceed one of the [`crate::Limits`]; the text names
    /// it.
    LimitExceeded(&'static str),
    /// The pixel data of a layer update does not decode.
    Codec(CodecError),
    /// A message only a receiver sends, or a second `Hello` or `Features`,
    /// arrived from the sender. The text names the message.
    UnexpectedMessage(&'static str),
    /// The sender did not open the session with `Hello`.
    HelloRequired,
    /// The sender used a feature that was not negotiated; the text names
    /// it.
    NotNegotiated(&'static str),
    /// A video message for a layer that is not a video layer.
    NotVideoLayer(u32),
    /// Pixels for a video layer, which takes only coded frames.
    IsVideoLayer(u32),
    /// The first frame of a video layer, or the first after a rescale, is
    /// not a key frame.
    KeyframeRequired(u32),
    /// A tile drawn from a slot that stores none.
    EmptyTile(u16),
    /// An audio packet arrived before the audio stream started.
    AudioNotStarted,
}

impl fmt::Display for ReceiverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReceiverError::UnsupportedVersion(v) => write!(f, "unsupported protocol version {v}"),
            ReceiverError::UnexpectedRole => write!(f, "peer is not a sender"),
            ReceiverError::UnknownOutput(o) => write!(f, "unknown output {o}"),
            ReceiverError::UnknownLayer(l) => write!(f, "unknown layer {l}"),
            ReceiverError::LayerExists(l) => write!(f, "layer {l} already exists"),
            ReceiverError::OutOfBounds => write!(f, "rectangle outside the layer"),
            ReceiverError::LimitExceeded(what) => write!(f, "limit exceeded: {what}"),
            ReceiverError::Codec(e) => write!(f, "pixel data: {e}"),
            ReceiverError::UnexpectedMessage(kind) => write!(f, "unexpected message: {kind}"),
            ReceiverError::HelloRequired => write!(f, "the session must start with hello"),
            ReceiverError::NotNegotiated(what) => write!(f, "feature not negotiated: {what}"),
            ReceiverError::NotVideoLayer(l) => write!(f, "layer {l} is not a video layer"),
            ReceiverError::IsVideoLayer(l) => write!(f, "layer {l} is a video layer"),
            ReceiverError::EmptyTile(slot) => write!(f, "tile slot {slot} keeps no tile"),
            ReceiverError::AudioNotStarted => write!(f, "an audio packet before the stream"),
            ReceiverError::KeyframeRequired(l) => {
                write!(f, "the first frame of video layer {l} is not a key frame")
            }
        }
    }
}

impl std::error::Error for ReceiverError {}

impl From<CodecError> for ReceiverError {
    fn from(e: CodecError) -> Self {
        ReceiverError::Codec(e)
    }
}
