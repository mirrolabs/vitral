// SPDX-License-Identifier: AGPL-3.0-only
//! The engine's configuration: the encodings it may use and the features
//! its sender offers.

use vitral_codec::Policy;

/// The engine's configuration. Each feature flag is announced in the
/// greeting only when set, so the receiver never uses a feature the sender
/// cannot handle.
#[derive(Debug, Clone, Copy)]
pub struct EngineConfig {
    /// The pixel encodings the engine may use. Only
    /// [`Policy::PreferLz4`] announces the compressed encodings, and
    /// [`Policy::RawOnly`] sends raw pixels whatever was negotiated.
    pub policy: Policy,
    /// The largest uncompressed size of one update message, in bytes.
    /// Larger updates are split into horizontal bands.
    pub max_update_bytes: usize,
    /// Accept pointer and keyboard input from the receiver. Only senders
    /// that can act on input, such as a compositor, should enable it.
    pub accept_input: bool,
    /// Accept fingers as a touch screen (`Touch`), besides pointer and
    /// keyboard: for senders that can deliver touches. Used only with
    /// `accept_input`.
    pub accept_touch: bool,
    /// Accept a tablet pen (`Pen`): for senders whose applications receive
    /// its pressure. Used only with `accept_input`.
    pub accept_pen: bool,
    /// Accept a finger's slide as scrolling by its distance
    /// (`FingerScroll`): for senders that take no fingers as a touch screen
    /// but scroll as a touchpad's fingers do. Used only with
    /// `accept_input`.
    pub accept_finger_scroll: bool,
    /// Accept typed text (`Text`), besides keys: for senders that can type
    /// characters whatever their keyboard layout. Used only with
    /// `accept_input`.
    pub accept_text: bool,
    /// Send the position of the text cursor (`Caret`): for senders that
    /// know it.
    pub caret: bool,
    /// Accept `Check` messages: for senders that compare them with what
    /// they recorded.
    pub checks: bool,
    /// List and move the desktop's windows (`WindowList`, `WindowRequest`,
    /// `TextFocus`): for senders whose desktop allows it.
    pub windows: bool,
    /// The desktop lists its windows only once its user logs in again
    /// (`caps::more::WINDOWS_AFTER_LOGIN`): announced without `windows`
    /// only, so that a device may say so.
    pub windows_after_login: bool,
    /// The video codecs this sender can encode, as capability bits
    /// (`caps::VIDEO_AV1`, ...), with `caps::VIDEO_MASK` and
    /// `caps::VIDEO_SCALE` where supported; none by default.
    pub video: u32,
    /// Send the computer's sound (`caps::AUDIO_OPUS`).
    pub audio: bool,
    /// The link can carry sound on a separate lane (`caps::AUDIO_LANE`), as
    /// a WebTransport link does. Used only with `audio`.
    pub audio_lane: bool,
    /// The link can carry `CursorMove` as unreliable WebTransport datagrams
    /// (`caps::CURSOR_DATAGRAMS`).
    pub cursor_datagrams: bool,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            policy: Policy::PreferLz4,
            max_update_bytes: 4 * 1024 * 1024,
            accept_input: false,
            accept_touch: false,
            accept_pen: false,
            accept_finger_scroll: false,
            accept_text: false,
            caret: false,
            checks: false,
            windows: false,
            windows_after_login: false,
            video: 0,
            audio: false,
            audio_lane: false,
            cursor_datagrams: false,
        }
    }
}
