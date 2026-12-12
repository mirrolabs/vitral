// SPDX-License-Identifier: AGPL-3.0-only
//! Errors of the engine's calls.

use std::fmt;

/// Why an engine call failed.
///
/// Two kinds of error share this type:
///
/// 1. Caller errors: a call the engine's state or arguments do not allow,
///    such as [`EngineError::UnknownLayer`] or [`EngineError::PixelCount`].
///    The link stays usable.
/// 2. Receiver errors, returned while checking what the receiver sent:
///    [`EngineError::HelloRequired`], [`EngineError::UnsupportedVersion`],
///    [`EngineError::UnexpectedRole`], [`EngineError::InvalidAck`],
///    [`EngineError::UnexpectedMessage`], [`EngineError::InvalidInput`], and
///    [`EngineError::NotNegotiated`] or [`EngineError::UnknownOutput`] from
///    [`crate::Engine::keyframe_requested`] and the input checks. The
///    receiver broke the protocol and the link should be closed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum EngineError {
    /// No output has this identifier.
    UnknownOutput(u16),
    /// An output with this identifier already exists.
    OutputExists(u16),
    /// No layer has this identifier.
    UnknownLayer(u32),
    /// A layer with this identifier already exists.
    LayerExists(u32),
    /// A width or height is zero or larger than the protocol allows, or a
    /// cursor or mask size does not match its pixels.
    InvalidSize,
    /// A cursor name other than lowercase letters, digits and `-`, or
    /// longer than the protocol allows.
    InvalidCursorName,
    /// A rectangle does not fit inside the layer.
    OutOfBounds,
    /// The pixel slice does not match the rectangle.
    PixelCount { expected: usize, found: usize },
    /// The receiver's `Hello` has not been accepted yet.
    NotConnected,
    /// [`Engine::accept_hello`](crate::Engine::accept_hello) was called twice.
    AlreadyConnected,
    /// The receiver's first message was not `Hello`.
    HelloRequired,
    /// The receiver speaks another protocol version.
    UnsupportedVersion(u16),
    /// The peer did not announce itself as a receiver.
    UnexpectedRole,
    /// The receiver acknowledged a frame that was never sent.
    InvalidAck { output: u16, seq: u64 },
    /// A feature the call or message needs was not negotiated; the text
    /// names it.
    NotNegotiated(&'static str),
    /// A video call on a layer that is not a video layer.
    NotVideoLayer(u32),
    /// Pixels for a video layer, which takes only coded frames.
    IsVideoLayer(u32),
    /// The first frame of a video layer, or the first after a rescale, must
    /// be a key frame.
    KeyframeRequired(u32),
    /// The receiver sent a message it may not send: input or a request
    /// whose feature was not negotiated, or a message only a sender sends.
    /// The text names the message.
    UnexpectedMessage(&'static str),
    /// A key or button code outside the range of input event codes, or more
    /// keys, buttons or fingers held at once than the engine tracks.
    InvalidInput,
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EngineError::UnknownOutput(o) => write!(f, "unknown output {o}"),
            EngineError::OutputExists(o) => write!(f, "output {o} already exists"),
            EngineError::UnknownLayer(l) => write!(f, "unknown layer {l}"),
            EngineError::LayerExists(l) => write!(f, "layer {l} already exists"),
            EngineError::InvalidSize => write!(f, "invalid size"),
            EngineError::InvalidCursorName => write!(f, "invalid cursor name"),
            EngineError::OutOfBounds => write!(f, "rectangle outside the layer"),
            EngineError::PixelCount { expected, found } => {
                write!(f, "expected {expected} pixels, found {found}")
            }
            EngineError::NotConnected => write!(f, "the receiver's hello has not arrived yet"),
            EngineError::AlreadyConnected => write!(f, "the session is already established"),
            EngineError::HelloRequired => write!(f, "the receiver did not start with hello"),
            EngineError::UnsupportedVersion(v) => write!(f, "unsupported protocol version {v}"),
            EngineError::UnexpectedRole => write!(f, "peer is not a receiver"),
            EngineError::InvalidAck { output, seq } => {
                write!(
                    f,
                    "acknowledgement of unsent frame {seq} on output {output}"
                )
            }
            EngineError::NotNegotiated(what) => write!(f, "feature not negotiated: {what}"),
            EngineError::NotVideoLayer(l) => write!(f, "layer {l} is not a video layer"),
            EngineError::IsVideoLayer(l) => write!(f, "layer {l} is a video layer"),
            EngineError::KeyframeRequired(l) => {
                write!(f, "the first frame of video layer {l} must be a key frame")
            }
            EngineError::UnexpectedMessage(kind) => write!(f, "unexpected message: {kind}"),
            EngineError::InvalidInput => write!(f, "invalid key or button"),
        }
    }
}

impl std::error::Error for EngineError {}
