// SPDX-License-Identifier: AGPL-3.0-only
//! Message types and wire format of the Vitral protocol, version 0.
//!
//! Vitral does not send a flat picture of the screen. The sender describes the
//! screen as a set of **layers** (background, windows, video, cursor). The
//! receiver keeps every layer in its own cache and composes them into the
//! final picture on each [`Message::Commit`]. Only what changes travels.
//!
//! `spec/protocol-v0.md` is the normative description of every message.
//!
//! Framing: every message is `[u32 little-endian payload length][payload]`,
//! and every payload starts with a one-byte message type ([`read_frame`],
//! [`write_frame`], [`encode`], [`decode`]).

pub mod caps;
pub mod keys;

mod audio;
mod codec;
mod cursor;
mod encoding;
mod input;
mod message;
mod options;
mod pixel;
mod placement;
mod rect;
mod screens;
mod text;
mod windows;
mod wire;

pub use audio::{
    audio_owner, valid_audio_name, AUDIO_FRAMES_US, AUDIO_PACKET_HEADER, MAX_AUDIO_NAME,
    MAX_AUDIO_PACKET,
};
pub use codec::{AudioCodec, Chroma, Codec};
pub use cursor::{valid_cursor_name, MAX_CURSOR_DENSITY, MAX_CURSOR_NAME};
pub use encoding::Encoding;
pub use input::{buttons, finger_scroll, pen, touch};
pub use options::{
    screen_flags, screen_mode, screen_request, valid_screen_request, REQUEST_SCALES,
};
pub use pixel::{blend, picture_hash};
pub use placement::Placement;
pub use rect::Rect;
pub use screens::{placement_order, valid_screens, Screen, MAX_SCREENS, SCREEN_SCALES};
pub use text::{valid_text, MAX_TEXT};
pub use windows::{
    valid_window_list, valid_window_text, window_request, window_text, ListedScreen, ListedWindow,
    MAX_LISTED_SCREENS, MAX_WINDOWS, MAX_WINDOW_NAME, MAX_WINDOW_TITLE, NO_SCREEN,
};
pub use wire::{decode, encode, read_frame, write_frame, DecodeError, MAX_FRAME_LEN};

/// The four bytes that open every [`Message::Hello`].
pub const MAGIC: [u8; 4] = *b"VTRL";
/// The protocol version this crate implements.
pub const VERSION: u16 = 0;

/// The largest width or height of a layer or output, in pixels.
pub const MAX_DIMENSION: u32 = 16_384;
/// The largest width or height of a tile a receiver keeps
/// ([`Message::TileKeep`]), in pixels.
pub const TILE: u32 = 64;
/// The number of tile slots a receiver keeps by default: 16 MiB of tiles.
pub const TILE_SLOTS: u16 = 1024;
/// The number of tile slots a receiver keeps when [`caps::TILES_4K`] was
/// negotiated: 64 MiB of tiles.
pub const TILE_SLOTS_4K: u16 = 4096;
/// The largest `alpha` of [`Message::LayerBlend`]; 256 keeps a colour, so
/// 512 doubles it.
pub const MAX_BLEND_ALPHA: u16 = 512;
/// The most certificate fingerprints one [`Message::Certificates`] carries.
pub const MAX_CERTIFICATES: usize = 16;

/// The side of the link a peer is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The peer that has a screen to show and sends its layers.
    Sender = 0,
    /// The peer that shows the sender's screen and sends input back.
    Receiver = 1,
}

impl TryFrom<u8> for Role {
    type Error = DecodeError;

    /// Reads the `role` byte of [`Message::Hello`].
    fn try_from(byte: u8) -> Result<Self, DecodeError> {
        match byte {
            0 => Ok(Role::Sender),
            1 => Ok(Role::Receiver),
            _ => Err(DecodeError::Invalid("unknown role")),
        }
    }
}

/// Reasons a sender gives in [`Message::Goodbye`]. Receivers treat any
/// other value as [`goodbye::STOPPING`].
pub mod goodbye {
    /// The sender stops sharing its screen; it may come back later.
    pub const STOPPING: u8 = 0;
    /// Another receiver took over this sender's screen; the receiver must
    /// not reconnect on its own.
    pub const REPLACED: u8 = 1;
}

/// Every message of protocol version 0.
///
/// Variants whose documentation names no direction go from the sender to
/// the receiver. Layer and video messages take effect at the next
/// [`Message::Commit`]; messages applied as they arrive say so.
///
/// Enumerated fields take one of two forms:
///
/// 1. Values that select how other data is read are Rust enums: [`Role`],
///    [`Encoding`], [`Codec`], [`AudioCodec`], [`Chroma`].
/// 2. Codes specific to one message are `u8` values with a constant module
///    beside the message: [`goodbye`], [`touch`], [`pen`], [`audio_owner`],
///    [`window_request`], [`screen_mode`], [`screen_request`]. The `LAST`
///    constant of such a module is the highest value this version defines.
///
/// The decoder rejects values this version does not define, in both forms.
/// The one exception is [`Message::Goodbye`]: receivers accept any reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// Both ways, first message on a link: the protocol version, the
    /// sender's or receiver's role and the features it supports
    /// ([`caps`]).
    Hello { version: u16, role: Role, caps: u32 },
    /// Both ways, right after the greetings when both announced
    /// [`caps::MORE`]: the second word of features ([`caps::more`]).
    Features { caps: u32 },
    /// Sender to receiver: the sender is about to close the link. `reason`
    /// is one of [`goodbye`].
    Goodbye { reason: u8 },
    /// Receiver to sender: the size of the receiver's screen, in pixels,
    /// for a sender that creates a screen to match it.
    ScreenSize { width: u32, height: u32 },
    /// Receiver to sender: the refresh rate of the receiver's screen, in
    /// hertz, for a sender that sets the rate of a screen it creates for it.
    DisplayRate { hz: u16 },
    /// Receiver to sender: the receiver's screens, its main screen first,
    /// for a sender that creates one output per screen ([`valid_screens`]).
    Screens { screens: Vec<Screen> },
    /// Declares or resizes an output: one screen the receiver shows.
    OutputConfig {
        output: u16,
        width: u32,
        height: u32,
        refresh_mhz: u32,
    },
    /// Creates a layer on an output, filled with black and hidden until
    /// placed.
    LayerCreate {
        layer: u32,
        output: u16,
        width: u32,
        height: u32,
    },
    /// Destroys a layer and frees its cache.
    LayerDestroy { layer: u32 },
    /// Moves a layer, changes its stacking order, or shows or hides it.
    /// No pixels travel.
    LayerPlace {
        layer: u32,
        x: i32,
        y: i32,
        z: i16,
        visible: bool,
    },
    /// Replaces the pixels of `rect` in a layer's cache.
    LayerUpdate {
        layer: u32,
        rect: Rect,
        encoding: Encoding,
        data: Vec<u8>,
    },
    /// Copies pixels within a layer's cache, as when its content scrolls.
    /// No pixels travel.
    LayerCopy {
        layer: u32,
        src: Rect,
        dst_x: u32,
        dst_y: u32,
    },
    /// Stores the current pixels of `src` of a layer in tile slot `slot`,
    /// replacing what the slot held. A tile is at most [`TILE`] by [`TILE`]
    /// pixels; `slot` is below [`TILE_SLOTS`], or [`TILE_SLOTS_4K`] with
    /// [`caps::TILES_4K`]. No pixels travel.
    TileKeep { layer: u32, src: Rect, slot: u16 },
    /// Draws the tile stored in `slot` at (`dst_x`, `dst_y`) of a layer.
    /// No pixels travel.
    TileDraw {
        slot: u16,
        layer: u32,
        dst_x: u32,
        dst_y: u32,
    },
    /// Fades `rect` of a layer: each colour `v` of each pixel becomes
    /// `((v * alpha + 128) >> 8) + beta`, clamped to 0..=255 ([`blend`]).
    ///
    /// `alpha` is at most [`MAX_BLEND_ALPHA`] and each `beta` is within
    /// ±255. No pixels travel.
    LayerBlend {
        layer: u32,
        rect: Rect,
        alpha: u16,
        beta: [i16; 3],
    },
    /// Sets the cursor picture: `width * height` ARGB8888 pixels, with the
    /// hotspot at (`hot_x`, `hot_y`). Applied immediately, not on commit.
    CursorImage {
        width: u16,
        height: u16,
        hot_x: u16,
        hot_y: u16,
        pixels: Vec<u32>,
    },
    /// Sender to receiver: the SHA-256 fingerprints of the certificates the
    /// sender will present on WebTransport (spec §3.3), the current one
    /// first, 1 to [`MAX_CERTIFICATES`] of them.
    ///
    /// A receiver page keeps them to reach the sender at the same address
    /// after the current certificate expires.
    Certificates { hashes: Vec<[u8; 32]> },
    /// Sets the resolution of the cursor pictures that follow: `density`
    /// picture pixels per output pixel along each side, 1 to
    /// [`MAX_CURSOR_DENSITY`].
    ///
    /// A finer picture is shown at the same size as at density 1, sharper
    /// where the receiver enlarges it. Applied immediately, not on commit.
    CursorDensity { density: u8 },
    /// Asks the receiver to show one of its own cursors, named as in CSS
    /// (`default`, `text`, `pointer`, `wait`, ...), or `none` to hide it.
    /// Applied immediately, not on commit.
    CursorShape { name: String },
    /// Moves, shows or hides the cursor. Applied immediately, not on commit.
    CursorMove {
        output: u16,
        x: i32,
        y: i32,
        visible: bool,
    },
    /// The key that seals cursor datagrams ([`caps::CURSOR_DATAGRAMS`],
    /// spec §5.9.1).
    CursorLane { key: [u8; 32] },
    /// The position of the text cursor on `output`: the rectangle at
    /// (`x`, `y`), `width` by `height` pixels, where typed text appears.
    /// Both sizes 0 mean there is no text cursor. Applied immediately, not
    /// on commit.
    Caret {
        output: u16,
        x: i32,
        y: i32,
        width: u16,
        height: u16,
    },
    /// Creates a video layer: a layer whose pixels come from a video stream
    /// coded with `codec`, with chroma sampling `chroma`. It is black and
    /// hidden until placed.
    VideoCreate {
        layer: u32,
        output: u16,
        width: u32,
        height: u32,
        codec: Codec,
        chroma: Chroma,
    },
    /// One coded picture of a video layer. Decoding starts at a key frame.
    VideoFrame {
        layer: u32,
        keyframe: bool,
        data: Vec<u8>,
    },
    /// Receiver to sender: the receiver needs a key frame to resume
    /// decoding the video layer.
    VideoKeyframeRequest { layer: u32 },
    /// Where a video layer is shown. Bit `i` of `bits`, least significant
    /// bit first, covers the `tile`-pixel square `i` of the layer, row by
    /// row. Where a bit is clear, the layers below show through.
    VideoMask {
        layer: u32,
        tile: u16,
        bits: Vec<u8>,
    },
    /// Changes the coded size of a video layer to `width` by `height` (even,
    /// at most the layer's display size); the next frame is a key frame
    /// ([`caps::VIDEO_SCALE`]).
    VideoScale { layer: u32, width: u32, height: u32 },
    /// Starts or restarts the audio stream (spec §5.18).
    ///
    /// The [`Message::AudioPacket`]s that follow are coded with `codec`,
    /// have `channels` channels (1 or 2) and hold `frame_us` of sound each,
    /// one of [`AUDIO_FRAMES_US`]. With `key`, the packets travel on the
    /// audio lane, sealed under that key ([`caps::AUDIO_LANE`]). Audio is
    /// never part of a frame: applied as it arrives.
    AudioStart {
        codec: AudioCodec,
        channels: u8,
        frame_us: u32,
        key: Option<[u8; 32]>,
    },
    /// One coded packet of the audio stream, 1 to [`MAX_AUDIO_PACKET`]
    /// bytes.
    ///
    /// `seq` increases by one per packet and wraps. `captured_us` is when
    /// the first sample was captured, in microseconds on the sender's
    /// monotonic clock. A packet of 2 bytes or fewer marks the start of
    /// silence.
    AudioPacket {
        seq: u32,
        captured_us: u64,
        data: Vec<u8>,
    },
    /// Receiver to sender: the user pressed the receiver's sound button.
    /// `play` asks to play the sound on this receiver, taking it from the
    /// device that had it; otherwise the receiver mutes it.
    AudioWant { play: bool },
    /// Sender to receiver: where the sound plays ([`audio_owner`]).
    ///
    /// `name` is the name the playing device gave when it paired, at most
    /// [`MAX_AUDIO_NAME`] bytes without control characters, or empty when
    /// the sound plays nowhere.
    AudioOwner { state: u8, name: String },
    /// Makes everything sent since the previous commit visible at once.
    Commit { output: u16, seq: u64, sent_us: u64 },
    /// Receiver to sender: frame `seq` is on screen. Echoes the commit's
    /// `sent_us`.
    Ack { output: u16, seq: u64, sent_us: u64 },
    /// Receiver to sender: the pointer is at (`x`, `y`) on `output`.
    PointerMotion { output: u16, x: i32, y: i32 },
    /// Receiver to sender: a pointer button changed state. `button` is a
    /// Linux input event code ([`buttons`]).
    PointerButton { button: u32, pressed: bool },
    /// Receiver to sender: scrolling, in 1/120 of a wheel step. Positive
    /// values scroll down and right.
    PointerAxis { horizontal: i32, vertical: i32 },
    /// Receiver to sender: a key changed state. `key` is a Linux input
    /// event code, which names the physical key ([`keys`]).
    Key { key: u32, pressed: bool },
    /// Receiver to sender: a finger on the picture of `output` changed
    /// phase ([`touch`]).
    ///
    /// (`x`, `y`) is in the output's pixels and `size` is the diameter of
    /// the contact, in pixels, or 0 when unknown. `id` stays the same from
    /// the moment the finger touches until it lifts.
    Touch {
        output: u16,
        id: u32,
        phase: u8,
        x: i32,
        y: i32,
        size: u16,
    },
    /// Receiver to sender: a finger sliding on the picture of `output`
    /// scrolls by as much as it moved, as a touchpad's fingers do
    /// ([`finger_scroll`], [`caps::more::FINGER_SCROLL`]).
    ///
    /// `horizontal` and `vertical` are in 1/[`finger_scroll::UNIT`] of the
    /// output's pixels; positive values scroll right and down. Phase
    /// [`finger_scroll::END`] says the finger lifted, and carries no
    /// distance.
    FingerScroll {
        output: u16,
        phase: u8,
        horizontal: i32,
        vertical: i32,
    },
    /// Receiver to sender: a tablet pen near or on the picture of `output`,
    /// at (`x`, `y`) in the output's pixels ([`pen`], [`caps::more::PEN`]).
    Pen {
        output: u16,
        phase: u8,
        x: i32,
        y: i32,
        pressure: u16,
        tilt_x: i8,
        tilt_y: i8,
        twist: u16,
        buttons: u8,
    },
    /// Receiver to sender: text from a keyboard that produces characters
    /// rather than key codes, such as a phone's ([`valid_text`]).
    ///
    /// The sender types the text as given, whatever its keyboard layout.
    Text { text: String },
    /// Receiver to sender: one diagnostic line for the sender's log, such
    /// as a stall the receiver noticed. Same limits as [`Message::Text`].
    Report { text: String },
    /// Receiver to sender: the [`picture_hash`] of `output` after frame
    /// `seq` was applied, so the sender can verify that the receiver shows
    /// exactly what the sender recorded.
    Check { output: u16, seq: u64, hash: u64 },
    /// Sender to receiver: the sender's screens and the windows on them,
    /// topmost first ([`valid_window_list`]). Applied as it arrives.
    ///
    /// The receiver may ask to bring a window to its own screen or to move
    /// it to another ([`Message::WindowRequest`]).
    WindowList {
        screens: Vec<ListedScreen>,
        windows: Vec<ListedWindow>,
    },
    /// Receiver to sender: an action on the sender's windows
    /// ([`window_request`]): list them now, bring window `id` to this
    /// receiver's screen, or move it to `screen` of the last list. Fields
    /// the action does not use are 0.
    WindowRequest { action: u8, id: u32, screen: u8 },
    /// Sender to receiver: a text field gained or lost focus on the screen
    /// this receiver shows. Applied as it arrives.
    TextFocus { focused: bool },
    /// Sender to receiver: how this receiver shows the sender's desktop.
    /// Applied as it arrives.
    ///
    /// - `mode`: one of [`screen_mode`].
    /// - `screen`: the index, in the last window list, of the screen the
    ///   receiver shows, or [`NO_SCREEN`].
    /// - `width`, `height`: the size of the picture it shows, or 0 when
    ///   unknown.
    /// - `scale`: the scale chosen for its own screen, in percent, or 0 for
    ///   the sender's default.
    /// - `flags`: [`screen_flags`].
    ScreenOptions {
        mode: u8,
        screen: u8,
        width: u32,
        height: u32,
        scale: u16,
        flags: u8,
    },
    /// Receiver to sender: a change the receiver asks for its own screen
    /// ([`screen_request`], [`valid_screen_request`]).
    ScreenRequest { action: u8, value: u16 },
}
