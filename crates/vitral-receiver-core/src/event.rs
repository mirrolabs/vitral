// SPDX-License-Identifier: AGPL-3.0-only
//! What the application reacts to after a message from the sender.

use vitral_proto::{AudioCodec, Chroma, Codec};

#[cfg(doc)]
use crate::{jitter, Receiver};
#[cfg(doc)]
use vitral_proto::Message;

/// Something the application should react to, returned by
/// [`Receiver::handle`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The sender is a compatible Vitral peer. `caps` holds the features both
    /// peers announced, which are the only ones the link may use.
    Connected { caps: u32 },
    /// The sender's second word of features arrived (`Features`). `caps`
    /// holds the features of that word both peers announced, which the
    /// link may use from now on.
    Features { caps: u32 },
    /// An output was declared or resized.
    OutputConfigured {
        output: u16,
        width: u32,
        height: u32,
        refresh_mhz: u32,
    },
    /// A new picture of `output` is ready. Acknowledge it with [`Message::Ack`].
    Frame { output: u16, seq: u64, sent_us: u64 },
    /// The cursor moved or changed; redraw `output` if it is on screen.
    CursorChanged { output: u16 },
    /// The sender asked for one of the receiver's own cursors, by CSS name,
    /// or `none` to hide it.
    CursorShape { name: String },
    /// The text cursor moved on `output`: the area (x, y, width, height)
    /// where typed text appears, or `None` when there is no text cursor.
    Caret {
        output: u16,
        area: Option<(i32, i32, u16, u16)>,
    },
    /// A video layer was created. The application starts a decoder for its
    /// stream, coded with `codec` in chroma subsampling `chroma`.
    VideoCreated {
        layer: u32,
        codec: Codec,
        chroma: Chroma,
        width: u32,
        height: u32,
    },
    /// A coded picture of a video layer. The application decodes it and
    /// hands the picture back with [`Receiver::set_video_picture`].
    VideoFrame {
        layer: u32,
        keyframe: bool,
        data: Vec<u8>,
    },
    /// A video layer was destroyed. The application stops its decoder.
    VideoDestroyed { layer: u32 },
    /// A video layer's coded size changed while its display size and mask
    /// stayed the same. The application reconfigures its decoder for
    /// `width` by `height`; the next frame is a key frame.
    VideoScaled { layer: u32, width: u32, height: u32 },
    /// The sender is about to close the link, for `reason`
    /// ([`vitral_proto::goodbye`]).
    Goodbye { reason: u8 },
    /// The fingerprints of the certificates the sender will present on
    /// WebTransport, the current one first. The application stores them to
    /// reach the sender later.
    Certificates { hashes: Vec<[u8; 32]> },
    /// The sender starts or restarts its audio stream. The application
    /// creates a decoder for `codec` with `channels` channels, for packets of
    /// `frame_us` of sound each ([`jitter`]).
    ///
    /// With `key`, the packets arrive on the audio lane, sealed under that
    /// key, instead of on the link.
    AudioStart {
        codec: AudioCodec,
        channels: u8,
        frame_us: u32,
        key: Option<[u8; 32]>,
    },
    /// A packet of the audio stream, to decode and play in `seq` order.
    /// Handed over as it arrives, never with a frame.
    AudioPacket {
        seq: u32,
        captured_us: u64,
        data: Vec<u8>,
    },
    /// Where the sound plays ([`vitral_proto::audio_owner`]): on the device
    /// named, or nowhere when `name` is empty. The application shows it.
    AudioOwner { state: u8, name: String },
    /// The key that seals cursor datagrams on this link
    /// ([`vitral_proto::caps::CURSOR_DATAGRAMS`]).
    CursorLane { key: [u8; 32] },
    /// The sender's screens and the windows on them, topmost first. The
    /// application may offer to bring a window to this device or move it to
    /// another screen. Handed over as it arrives, never with a frame.
    WindowList {
        screens: Vec<vitral_proto::ListedScreen>,
        windows: Vec<vitral_proto::ListedWindow>,
    },
    /// A text field gained or lost focus on the sender's screen this device
    /// shows. An application with an on-screen keyboard may open or close
    /// it.
    TextFocus { focused: bool },
    /// How this device shows the sender's desktop, and what it may change
    /// for its own screen (`ScreenOptions`), for the application to offer.
    ScreenOptions {
        mode: u8,
        screen: u8,
        width: u32,
        height: u32,
        scale: u16,
        flags: u8,
    },
}
