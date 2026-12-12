// SPDX-License-Identifier: AGPL-3.0-only
//! Receiver-side state of a Vitral link: a cache of layers and a compositor.
//!
//! [`Receiver::handle`] applies one message at a time and may return an
//! [`Event`] for the application. Layer changes go to the cache immediately.
//! The picture of an output is recomposed only on
//! [`vitral_proto::Message::Commit`], so a frame is never shown half-built.
//! The cursor is kept apart from the composed picture and drawn on top by
//! [`Receiver::present`], so moving it never requires recomposition.
//!
//! Every message is untrusted input. The session must open with a
//! [`vitral_proto::Message::Hello`]. Optional features are accepted only once
//! both peers have announced them. Sizes are checked against the cache and
//! against the memory [`Limits`]. Any [`ReceiverError`] is a protocol
//! violation, after which the application closes the link. The applications
//! `vitral-receiver` and `vitral-web` drive this crate; `vitral-engine` is its
//! counterpart on the sender.

use std::collections::BTreeMap;

use vitral_proto::{caps, Message, Rect, Role, VERSION};

mod audio;
mod blend;
mod caret;
mod cursor;
mod draw;
mod error;
mod event;
mod features;
pub mod jitter;
mod mask;
mod messages;
mod tiles;
mod update;
mod video;
mod windows;

pub use cursor::CursorImage;
use draw::{clip, draw_cursor, draw_layer};
pub use error::ReceiverError;
pub use event::Event;

/// What applying a message tells the application, if anything.
type Applied = Result<Option<Event>, ReceiverError>;

/// Fails with [`ReceiverError::NotNegotiated`], naming `feature`, unless
/// every bit of `cap` is set in `negotiated`.
fn require(negotiated: u32, cap: u32, feature: &'static str) -> Result<(), ReceiverError> {
    if negotiated & cap != cap {
        return Err(ReceiverError::NotNegotiated(feature));
    }
    Ok(())
}

/// Limits that protect the receiver from a misbehaving sender.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Total bytes of pixels the receiver may hold (layers and outputs).
    pub max_cache_bytes: u64,
    /// Maximum number of layers.
    pub max_layers: usize,
    /// Maximum number of outputs.
    pub max_outputs: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_cache_bytes: 1 << 30,
            max_layers: 4096,
            max_outputs: 16,
        }
    }
}

/// One composed screen.
pub struct Output {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Refresh rate in millihertz, as the sender declared it.
    pub refresh_mhz: u32,
    /// Composed picture without the cursor, XRGB8888, row-major.
    pub pixels: Vec<u32>,
    /// Area to compose again at the next commit.
    pending: Option<Rect>,
    /// Area that changed on screen, cursor included, since the application
    /// last asked ([`Receiver::take_damage`]).
    shown: Option<Rect>,
}

/// What the receiver knows of a video layer.
#[derive(Debug, Default)]
struct VideoState {
    /// A key frame arrived since the layer was created or rescaled; until
    /// then, frames must be key frames.
    started: bool,
    /// The application set a decoded picture since the layer was last
    /// shown; until then, the layers below show through.
    pictured: bool,
}

/// One layer in the cache.
struct Layer {
    output: u16,
    width: u32,
    height: u32,
    /// The layer's pixels, row-major: for a video layer, its last decoded
    /// picture.
    pixels: Vec<u32>,
    x: i32,
    y: i32,
    z: i16,
    visible: bool,
    /// `Some` for a video layer.
    video: Option<VideoState>,
    /// For a video layer: where it shows, if not everywhere.
    mask: Option<mask::Mask>,
}

/// The cursor: the picture the receiver draws, at the output's own size,
/// and the finer one the sender sent, if any ([`cursor`]).
#[derive(Default)]
struct Cursor {
    width: u32,
    height: u32,
    hot_x: u32,
    hot_y: u32,
    pixels: Vec<u32>,
    fine: Option<cursor::Fine>,
    /// The density of the pictures that follow, in picture pixels per output
    /// pixel along each side (`CursorDensity`); 1 until the sender sets it.
    density: u8,
    output: u16,
    x: i32,
    y: i32,
    visible: bool,
}

/// Receiver-side state of one Vitral link.
pub struct Receiver {
    limits: Limits,
    /// Features this receiver announces.
    caps: u32,
    /// Features both peers announced; `None` until the sender's `Hello`.
    negotiated: Option<u32>,
    /// The second word of features ([`Receiver::with_more_caps`]).
    more_caps: features::SecondCaps,
    /// Bytes of pixels held by layers and outputs.
    cache_bytes: u64,
    outputs: BTreeMap<u16, Output>,
    layers: BTreeMap<u32, Layer>,
    cursor: Cursor,
    /// True while the application shows the cursor itself, outside the
    /// picture: then the picture never includes it.
    cursor_local: bool,
    /// Counts the cursor pictures received.
    cursor_serial: u64,
    /// Tiles stored for the sender to draw again ([`tiles`]).
    tiles: tiles::Tiles,
    /// An `AudioStart` arrived, so audio packets may follow.
    audio_started: bool,
}

impl Default for Receiver {
    fn default() -> Self {
        Self::new(Limits::default())
    }
}

impl Receiver {
    /// A receiver that announces every feature of the first word except
    /// those an application must opt into with [`Receiver::with_caps`] when
    /// it supports them: video codecs and scaling, touch, typed text, the
    /// text cursor, audio and its lane, several screens, and cursor
    /// datagrams. It announces no feature of the second word
    /// ([`Receiver::with_more_caps`]).
    pub fn new(limits: Limits) -> Self {
        let unless_asked = caps::VIDEO
            | caps::VIDEO_SCALE
            | caps::TOUCH
            | caps::TEXT
            | caps::CARET
            | caps::AUDIO_OPUS
            | caps::AUDIO_LANE
            | caps::SCREENS
            | caps::CURSOR_DATAGRAMS;
        Self::with_caps(limits, caps::ALL & !unless_asked)
    }

    /// A receiver that announces only the features in `caps`.
    ///
    /// A receiver with `max_cache_bytes` below 64 MiB never announces
    /// `caps::TILES_4K`, so its tile slots stay within 16 MiB. The second
    /// word of features is announced with [`Receiver::with_more_caps`].
    pub fn with_caps(limits: Limits, caps: u32) -> Self {
        const TILES_4K_BYTES: u64 = 64 << 20;
        let mut caps = caps & caps::ALL & !caps::MORE;
        if limits.max_cache_bytes < TILES_4K_BYTES {
            caps &= !caps::TILES_4K;
        }
        Self {
            limits,
            caps,
            negotiated: None,
            more_caps: features::SecondCaps::default(),
            cache_bytes: 0,
            outputs: BTreeMap::new(),
            layers: BTreeMap::new(),
            cursor: Cursor::default(),
            cursor_local: false,
            cursor_serial: 0,
            tiles: tiles::Tiles::default(),
            audio_started: false,
        }
    }

    /// The greeting this receiver sends as soon as the link is open.
    #[must_use]
    pub fn hello(&self) -> Message {
        Message::Hello {
            version: VERSION,
            role: Role::Receiver,
            caps: self.caps,
        }
    }

    /// The features both peers announced, once the sender's `Hello` arrived.
    pub fn negotiated(&self) -> Option<u32> {
        self.negotiated
    }

    /// A composed output, if it exists.
    pub fn output(&self, output: u16) -> Option<&Output> {
        self.outputs.get(&output)
    }

    /// The identifiers of every configured output.
    pub fn outputs(&self) -> impl Iterator<Item = u16> + '_ {
        self.outputs.keys().copied()
    }

    /// The bytes of pixels currently held by layers and outputs.
    pub fn cache_bytes(&self) -> u64 {
        self.cache_bytes
    }

    /// Applies one message from the sender and returns what the application
    /// should react to, if anything.
    ///
    /// Any error is a protocol violation: the application should close the link.
    pub fn handle(&mut self, msg: Message) -> Result<Option<Event>, ReceiverError> {
        if let Message::Hello {
            version,
            role,
            caps: offered,
        } = msg
        {
            if self.negotiated.is_some() {
                return Err(ReceiverError::UnexpectedMessage("second hello"));
            }
            if version != VERSION {
                return Err(ReceiverError::UnsupportedVersion(version));
            }
            if role != Role::Sender {
                return Err(ReceiverError::UnexpectedRole);
            }
            let caps = caps::negotiate(self.caps, offered);
            self.negotiated = Some(caps);
            return Ok(Some(Event::Connected { caps }));
        }
        let caps = self.negotiated.ok_or(ReceiverError::HelloRequired)?;
        self.apply(msg, caps)
    }

    /// Copies the composed picture of `output` into `target`, resized as
    /// needed, and draws the cursor on top unless the application shows it
    /// itself. Returns the output's size, or `None` for an unknown output.
    pub fn present(&self, output: u16, target: &mut Vec<u32>) -> Option<(u32, u32)> {
        self.present_with_cursor(output, !self.cursor_local, target)
    }

    /// Copies the composed picture of `output` into `target`, resized as
    /// needed, and draws the cursor on top if `cursor` is true and the
    /// cursor is visible on `output`. Returns the output's size, or `None`
    /// for an unknown output.
    pub fn present_with_cursor(
        &self,
        output: u16,
        cursor: bool,
        target: &mut Vec<u32>,
    ) -> Option<(u32, u32)> {
        let o = self.outputs.get(&output)?;
        target.clear();
        target.extend_from_slice(&o.pixels);
        if cursor && self.cursor_at(output).is_some() {
            draw_cursor(target, Rect::new(0, 0, o.width, o.height), &self.cursor);
        }
        Some((o.width, o.height))
    }

    /// The [`vitral_proto::picture_hash`] of the composed picture of
    /// `output`, without the cursor: what the receiver reports it shows
    /// ([`Message::Check`]).
    pub fn picture_hash(&self, output: u16) -> Option<u64> {
        let o = self.outputs.get(&output)?;
        Some(vitral_proto::picture_hash(o.pixels.iter().copied()))
    }

    /// The area of `output` that changed on screen, cursor included, since
    /// the last call, or `None` if nothing did. Applications that keep the
    /// picture they showed redraw only this area, with
    /// [`Receiver::present_rect`].
    pub fn take_damage(&mut self, output: u16) -> Option<Rect> {
        self.outputs.get_mut(&output)?.shown.take()
    }

    /// Writes the picture of `output` inside `rect`, cursor included, into
    /// `target` (`rect.w * rect.h` pixels, row-major). Returns `false` if the
    /// output does not exist or `rect` does not fit in it.
    pub fn present_rect(&self, output: u16, rect: Rect, target: &mut Vec<u32>) -> bool {
        let Some(o) = self.outputs.get(&output) else {
            return false;
        };
        if rect.is_empty() || !rect.fits_in(o.width, o.height) {
            return false;
        }
        target.clear();
        for row in rect.y..rect.y + rect.h {
            let start = (row * o.width + rect.x) as usize;
            target.extend_from_slice(&o.pixels[start..start + rect.w as usize]);
        }
        if self.cursor_drawn_on(output) {
            draw_cursor(target, rect, &self.cursor);
        }
        true
    }

    /// The pixels [`Self::present_rect`] would write for `rect`, borrowed
    /// from the picture of `output` without a copy. Only possible where
    /// `rect` spans whole rows and the picture does not include the cursor;
    /// `None` otherwise.
    pub fn present_rows(&self, output: u16, rect: Rect) -> Option<&[u32]> {
        let o = self.outputs.get(&output)?;
        let whole = rect.x == 0 && rect.w == o.width && !rect.is_empty();
        if !whole || !rect.fits_in(o.width, o.height) || self.cursor_drawn_on(output) {
            return None;
        }
        let start = rect.y as usize * o.width as usize;
        o.pixels.get(start..start + rect.area() as usize)
    }

    /// Marks (`x`, `y`, `w`, `h`) of `output` to be composed again at its
    /// next commit, after which it counts as damaged on screen.
    fn damage(&mut self, output: u16, x: i32, y: i32, w: u32, h: u32) {
        let Some(o) = self.outputs.get_mut(&output) else {
            return;
        };
        if let Some(part) = clip(x, y, w, h, o.width, o.height) {
            let r = part.target_rect();
            o.pending = Some(o.pending.map_or(r, |p| p.union(r)));
        }
    }

    /// Accounts for `add` new bytes of pixels and `release` freed ones,
    /// failing if the total would exceed [`Limits::max_cache_bytes`].
    fn reserve(&mut self, add: u64, release: u64) -> Result<(), ReceiverError> {
        let total = self.cache_bytes.saturating_sub(release).saturating_add(add);
        if total > self.limits.max_cache_bytes {
            return Err(ReceiverError::LimitExceeded("cache memory"));
        }
        self.cache_bytes = total;
        Ok(())
    }

    /// Composes the part of `output` that changed since the last commit.
    fn compose(&mut self, output: u16) -> Result<(), ReceiverError> {
        let out = self
            .outputs
            .get_mut(&output)
            .ok_or(ReceiverError::UnknownOutput(output))?;
        let Some(area) = out.pending.take() else {
            return Ok(());
        };
        out.shown = Some(out.shown.map_or(area, |s| s.union(area)));
        let width = out.width as usize;
        for row in area.y..area.y + area.h {
            let start = row as usize * width + area.x as usize;
            out.pixels[start..start + area.w as usize].fill(0);
        }
        let mut stack: Vec<(&u32, &Layer)> = self
            .layers
            .iter()
            .filter(|(_, l)| {
                l.output == output
                    && l.visible
                    && l.video.as_ref().is_none_or(|video| video.pictured)
            })
            .collect();
        stack.sort_by_key(|(id, l)| (l.z, **id));
        for (_, l) in stack {
            draw_layer(&mut out.pixels, out.width, out.height, area, l);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
