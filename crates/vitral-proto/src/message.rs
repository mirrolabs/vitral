// SPDX-License-Identifier: AGPL-3.0-only
//! Classification of a [`Message`]: its short name for logs, and the groups
//! of messages that are not part of a frame.

use crate::Message;

impl Message {
    /// The message's short name, for logs and statistics.
    pub fn kind(&self) -> &'static str {
        match self {
            Message::Hello { .. } => "hello",
            Message::Features { .. } => "features",
            Message::Goodbye { .. } => "goodbye",
            Message::ScreenSize { .. } => "screen-size",
            Message::DisplayRate { .. } => "display-rate",
            Message::Screens { .. } => "screens",
            Message::OutputConfig { .. } => "output-config",
            Message::LayerCreate { .. } => "layer-create",
            Message::LayerDestroy { .. } => "layer-destroy",
            Message::LayerPlace { .. } => "layer-place",
            Message::LayerUpdate { .. } => "layer-update",
            Message::LayerCopy { .. } => "layer-copy",
            Message::TileKeep { .. } => "tile-keep",
            Message::TileDraw { .. } => "tile-draw",
            Message::LayerBlend { .. } => "layer-blend",
            Message::CursorImage { .. } => "cursor-image",
            Message::CursorDensity { .. } => "cursor-density",
            Message::Certificates { .. } => "certificates",
            Message::CursorMove { .. } => "cursor-move",
            Message::CursorLane { .. } => "cursor-lane",
            Message::CursorShape { .. } => "cursor-shape",
            Message::Caret { .. } => "caret",
            Message::VideoCreate { .. } => "video-create",
            Message::VideoFrame { .. } => "video-frame",
            Message::VideoKeyframeRequest { .. } => "video-keyframe-request",
            Message::VideoMask { .. } => "video-mask",
            Message::VideoScale { .. } => "video-scale",
            Message::AudioStart { .. } => "audio-start",
            Message::AudioPacket { .. } => "audio-packet",
            Message::AudioWant { .. } => "audio-want",
            Message::AudioOwner { .. } => "audio-owner",
            Message::Commit { .. } => "commit",
            Message::Ack { .. } => "ack",
            Message::PointerMotion { .. } => "pointer-motion",
            Message::PointerButton { .. } => "pointer-button",
            Message::PointerAxis { .. } => "pointer-axis",
            Message::Key { .. } => "key",
            Message::Touch { .. } => "touch",
            Message::FingerScroll { .. } => "finger-scroll",
            Message::Pen { .. } => "pen",
            Message::Text { .. } => "text",
            Message::Report { .. } => "report",
            Message::Check { .. } => "check",
            Message::WindowList { .. } => "window-list",
            Message::WindowRequest { .. } => "window-request",
            Message::TextFocus { .. } => "text-focus",
            Message::ScreenOptions { .. } => "screen-options",
            Message::ScreenRequest { .. } => "screen-request",
        }
    }

    /// Returns true for input: pointer, key, touch, finger scrolling, pen
    /// and text messages, which travel from the receiver to the sender.
    pub fn is_input(&self) -> bool {
        matches!(
            self,
            Message::PointerMotion { .. }
                | Message::PointerButton { .. }
                | Message::PointerAxis { .. }
                | Message::Key { .. }
                | Message::Touch { .. }
                | Message::FingerScroll { .. }
                | Message::Pen { .. }
                | Message::Text { .. }
        )
    }

    /// Returns true for the window list messages (spec §5.21), which are
    /// applied as they arrive and are never part of a frame.
    pub fn is_windows(&self) -> bool {
        matches!(
            self,
            Message::WindowList { .. }
                | Message::WindowRequest { .. }
                | Message::TextFocus { .. }
                | Message::ScreenOptions { .. }
                | Message::ScreenRequest { .. }
        )
    }

    /// Returns true for the audio messages sent by the sender, which are
    /// applied as they arrive and are never part of a frame.
    pub fn is_audio(&self) -> bool {
        matches!(
            self,
            Message::AudioStart { .. } | Message::AudioPacket { .. } | Message::AudioOwner { .. }
        )
    }

    /// Returns true for cursor and caret messages, which senders send ahead
    /// of queued layer messages.
    pub fn is_cursor(&self) -> bool {
        matches!(
            self,
            Message::CursorImage { .. }
                | Message::CursorDensity { .. }
                | Message::CursorMove { .. }
                | Message::CursorShape { .. }
                | Message::Caret { .. }
        )
    }
}
