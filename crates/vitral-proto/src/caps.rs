// SPDX-License-Identifier: AGPL-3.0-only
//! Feature bits announced in [`crate::Message::Hello`] (spec §4.2).
//!
//! Each peer announces the optional features it supports. A link may use
//! only the features both peers announced ([`negotiate`]); using any other
//! is a protocol error. Where a bit means something different for each
//! side, its documentation says what the receiver and the sender do.

/// The peer understands [`crate::Encoding::Lz4`].
pub const LZ4: u32 = 1 << 0;
/// The peer understands [`crate::Message::LayerCopy`].
pub const LAYER_COPY: u32 = 1 << 1;
/// Receiver: it sends pointer and keyboard input. Sender: it accepts it.
pub const INPUT: u32 = 1 << 2;
/// Receiver: it decodes AV1 video layers. Sender: it encodes them.
pub const VIDEO_AV1: u32 = 1 << 3;
/// Receiver: it decodes VP9 video layers. Sender: it encodes them.
pub const VIDEO_VP9: u32 = 1 << 4;
/// Receiver: it decodes H.264 video layers. Sender: it encodes them.
pub const VIDEO_H264: u32 = 1 << 5;
/// Receiver: it decodes HEVC (H.265) video layers. Sender: it encodes them.
///
/// HEVC codes the same pictures as H.264 in about a third fewer bits.
pub const VIDEO_HEVC: u32 = 1 << 14;
/// Receiver: it decodes AV1 video layers in 4:4:4 (High profile) in
/// hardware. Sender: it may encode them. Used only with [`VIDEO_AV1`].
pub const VIDEO_AV1_444: u32 = 1 << 20;
/// Receiver: it decodes HEVC video layers in 4:4:4 (Main 4:4:4, from the
/// Range Extensions). Sender: it may encode them. Used only with
/// [`VIDEO_HEVC`].
pub const VIDEO_HEVC_444: u32 = 1 << 21;
/// Every 4:4:4 variant of a video codec.
pub const VIDEO_444: u32 = VIDEO_AV1_444 | VIDEO_HEVC_444;
/// Every video codec and its 4:4:4 variants.
pub const VIDEO: u32 = VIDEO_AV1 | VIDEO_VP9 | VIDEO_H264 | VIDEO_HEVC | VIDEO_444;
/// Receiver: it sends the size of its screen with
/// [`crate::Message::ScreenSize`]. Sender: it accepts that message.
pub const SCREEN_SIZE: u32 = 1 << 6;
/// Receiver: it sends fingers on its screen as [`crate::Message::Touch`].
/// Sender: it accepts them as a touch screen. Used only with [`INPUT`].
pub const TOUCH: u32 = 1 << 7;
/// Receiver: it sends text from a keyboard that produces characters rather
/// than key codes, as [`crate::Message::Text`]. Sender: it types it. Used
/// only with [`INPUT`].
pub const TEXT: u32 = 1 << 8;
/// Sender: it sends the position of the text cursor with
/// [`crate::Message::Caret`]. Receiver: it uses it to show where the user
/// types.
pub const CARET: u32 = 1 << 9;
/// The peer understands [`crate::Encoding::Lz4Sub`]: LZ4 of each pixel's
/// difference from the pixel to its left.
pub const LZ4_SUB: u32 = 1 << 10;
/// The peer understands [`crate::Encoding::Zstd`]: a Zstandard frame,
/// smaller than LZ4 for large updates on slow links.
pub const ZSTD: u32 = 1 << 11;
/// The peer stores tiles of its layers and draws them again on request
/// ([`crate::Message::TileKeep`], [`crate::Message::TileDraw`]).
pub const TILES: u32 = 1 << 12;
/// The peer fades areas of layers on request
/// ([`crate::Message::LayerBlend`]).
pub const BLEND: u32 = 1 << 13;
/// The peer shows a video layer only in the tiles a
/// [`crate::Message::VideoMask`] selects.
pub const VIDEO_MASK: u32 = 1 << 15;
/// Receiver: it may send diagnostic lines ([`crate::Message::Report`]).
/// Sender: it writes them to its log.
pub const REPORT: u32 = 1 << 16;
/// Receiver: it may send the hash of what it shows
/// ([`crate::Message::Check`]). Sender: it compares that hash with what it
/// recorded and logs the result.
pub const CHECK: u32 = 1 << 17;
/// Receiver: it accepts cursor pictures at a higher resolution than the
/// output ([`crate::Message::CursorDensity`]). Sender: it may send them.
pub const CURSOR_DENSITY: u32 = 1 << 18;
/// Sender: it may announce the certificates it will present on
/// WebTransport ([`crate::Message::Certificates`]). Receiver: it stores
/// them.
pub const CERTIFICATES: u32 = 1 << 19;
/// Sender: it sends the sound it plays as an Opus stream
/// ([`crate::Message::AudioStart`], [`crate::Message::AudioPacket`]).
/// Receiver: it plays it.
pub const AUDIO_OPUS: u32 = 1 << 22;
/// Receiver: it may announce several screens with
/// [`crate::Message::Screens`] and shows one output on each. Sender: it
/// accepts that message.
pub const SCREENS: u32 = 1 << 23;
/// On WebTransport links: the sender sends audio packets on a separate
/// stream, the audio lane, sealed under the key that
/// [`crate::Message::AudioStart`] carries, so they never wait behind
/// pictures. Receiver: it reads that stream. Used only with [`AUDIO_OPUS`].
pub const AUDIO_LANE: u32 = 1 << 24;
/// Receiver: it sends the refresh rate of its screen with
/// [`crate::Message::DisplayRate`]. Sender: it accepts that message.
pub const DISPLAY_RATE: u32 = 1 << 25;
/// The peer understands [`crate::Encoding::Packed`]: solid fills, 1, 2 or
/// 4-bit palettes, and 24-bit planar compression.
pub const PACKED: u32 = 1 << 26;
/// Receiver: it accepts [`crate::Message::VideoScale`] and reconfigures a
/// video layer's decoder for a smaller coded size, keeping the layer's
/// display size and mask.
pub const VIDEO_SCALE: u32 = 1 << 27;
/// The peer keeps up to [`crate::TILE_SLOTS_4K`] tiles in memory instead
/// of [`crate::TILE_SLOTS`], so more redraws cost no pixel bytes.
pub const TILES_4K: u32 = 1 << 28;
/// The peer decodes planar Zstandard forms of [`crate::Encoding::Packed`]
/// that use the built-in desktop dictionary (sent only in compact mode on
/// slow links).
pub const ZSTD_DICT: u32 = 1 << 29;
/// On WebTransport links: the sender may send [`crate::Message::CursorMove`]
/// as unreliable datagrams sealed under the key of
/// [`crate::Message::CursorLane`], so cursor moves never wait behind frames
/// or retransmissions.
pub const CURSOR_DATAGRAMS: u32 = 1 << 30;
/// The peer announces more features in a second word ([`more`]).
///
/// It sends [`crate::Message::Features`] right after accepting a greeting
/// that also announced this bit, and accepts the other peer's. This is the
/// last bit of the first word.
pub const MORE: u32 = 1 << 31;
/// Every feature this version of the protocol defines.
pub const ALL: u32 = LZ4
    | LAYER_COPY
    | INPUT
    | VIDEO
    | SCREEN_SIZE
    | TOUCH
    | TEXT
    | CARET
    | LZ4_SUB
    | ZSTD
    | TILES
    | BLEND
    | VIDEO_MASK
    | REPORT
    | CHECK
    | CURSOR_DENSITY
    | CERTIFICATES
    | AUDIO_OPUS
    | SCREENS
    | AUDIO_LANE
    | DISPLAY_RATE
    | PACKED
    | VIDEO_SCALE
    | TILES_4K
    | ZSTD_DICT
    | CURSOR_DATAGRAMS
    | MORE;

/// The features a link may use: those both peers announced. Bits this
/// version does not define are ignored, so newer peers stay compatible.
#[must_use]
pub const fn negotiate(local: u32, remote: u32) -> u32 {
    local & remote & ALL
}

/// The names of the features set in `bits`, for logs.
#[must_use]
pub fn names(bits: u32) -> Vec<&'static str> {
    [
        (LZ4, "lz4"),
        (LAYER_COPY, "layer-copy"),
        (INPUT, "input"),
        (VIDEO_AV1, "av1"),
        (VIDEO_VP9, "vp9"),
        (VIDEO_H264, "h264"),
        (VIDEO_HEVC, "hevc"),
        (VIDEO_AV1_444, "av1-444"),
        (VIDEO_HEVC_444, "hevc-444"),
        (VIDEO_MASK, "video-mask"),
        (VIDEO_SCALE, "video-scale"),
        (REPORT, "report"),
        (CHECK, "check"),
        (CURSOR_DENSITY, "cursor-density"),
        (CURSOR_DATAGRAMS, "cursor-datagrams"),
        (CERTIFICATES, "certificates"),
        (AUDIO_OPUS, "opus"),
        (AUDIO_LANE, "audio-lane"),
        (SCREEN_SIZE, "screen-size"),
        (SCREENS, "screens"),
        (DISPLAY_RATE, "display-rate"),
        (TOUCH, "touch"),
        (TEXT, "text"),
        (CARET, "caret"),
        (LZ4_SUB, "lz4-sub"),
        (ZSTD, "zstd"),
        (ZSTD_DICT, "zstd-dict"),
        (PACKED, "packed"),
        (TILES, "tiles"),
        (TILES_4K, "tiles-4k"),
        (BLEND, "blend"),
        (MORE, "more"),
    ]
    .into_iter()
    .filter(|(bit, _)| bits & bit != 0)
    .map(|(_, name)| name)
    .collect()
}

/// The second word of features (spec §4.2.1), announced in
/// [`crate::Message::Features`] once both peers announced [`MORE`].
/// Negotiated like the first word.
pub mod more {
    /// Sender: it lists its windows ([`crate::Message::WindowList`]), moves
    /// one where a receiver asks ([`crate::Message::WindowRequest`]),
    /// reports when a text field has focus on its screen
    /// ([`crate::Message::TextFocus`]), and describes how the receiver shows
    /// its desktop and what the receiver may change
    /// ([`crate::Message::ScreenOptions`], [`crate::Message::ScreenRequest`]).
    /// Receiver: it accepts these messages and may send requests.
    pub const WINDOWS: u32 = 1 << 0;
    /// Receiver: it sends a tablet pen as [`crate::Message::Pen`], with its
    /// pressure, tilt and buttons. Sender: it accepts it as a pen whose
    /// pressure its applications receive. Used only with [`super::INPUT`].
    pub const PEN: u32 = 1 << 1;
    /// Sender: its desktop lists its windows only once its user logs in
    /// again, as when the desktop's extension that lists them is installed
    /// and enabled but not loaded yet; announced only without [`WINDOWS`].
    /// Receiver: it may say so to its user, and sends
    /// [`crate::Message::WindowRequest`] only to ask for the list.
    pub const WINDOWS_AFTER_LOGIN: u32 = 1 << 2;
    /// Receiver: it sends a finger's slide as
    /// [`crate::Message::FingerScroll`], the distance it moved in the
    /// output's pixels, where the sender takes no fingers as a touch screen
    /// ([`super::TOUCH`]). Sender: it scrolls by that distance as a
    /// touchpad's fingers do, and lets its programs go on by themselves
    /// once the finger lifts. Used only with [`super::INPUT`].
    pub const FINGER_SCROLL: u32 = 1 << 3;
    /// Receiver: it understands [`crate::screen_flags::INTEGER_SCALE`] in
    /// [`crate::Message::ScreenOptions`] and hides fractional scale choices
    /// (`125 %`, `150 %`, `175 %`) when set.
    pub const INTEGER_SCALE: u32 = 1 << 4;
    /// The peer understands [`crate::Encoding::Delta`]: a rectangle's new
    /// pixels as their difference from those the receiver holds there.
    pub const DELTA: u32 = 1 << 5;
    /// Every feature of the second word this version defines.
    pub const ALL: u32 =
        WINDOWS | PEN | WINDOWS_AFTER_LOGIN | FINGER_SCROLL | INTEGER_SCALE | DELTA;

    /// The features of the second word a link may use: those both peers
    /// announced. Bits this version does not define are ignored.
    #[must_use]
    pub const fn negotiate(local: u32, remote: u32) -> u32 {
        local & remote & ALL
    }

    /// The names of the features of the second word set in `bits`, for
    /// logs.
    #[must_use]
    pub fn names(bits: u32) -> Vec<&'static str> {
        [
            (WINDOWS, "windows"),
            (PEN, "pen"),
            (WINDOWS_AFTER_LOGIN, "windows-after-login"),
            (FINGER_SCROLL, "finger-scroll"),
            (INTEGER_SCALE, "integer-scale"),
            (DELTA, "delta"),
        ]
        .into_iter()
        .filter(|(bit, _)| bits & bit != 0)
        .map(|(_, name)| name)
        .collect()
    }
}
