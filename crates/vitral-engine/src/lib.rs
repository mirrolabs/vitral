// SPDX-License-Identifier: AGPL-3.0-only
//! Sender-side state of a Vitral link.
//!
//! [`Engine`] keeps a mirror of what the receiver has cached for every layer.
//! The caller describes the current state of the screen: outputs, layers,
//! their pixels and placement, the cursor. The engine compares that state
//! with the mirror and queues only the messages that bring the receiver up to
//! date. [`Engine::commit`] drains the queue and closes the frame. The engine
//! performs no I/O: it returns [`Message`] values, which a link from
//! `vitral-transport` carries to a receiver such as `vitral-receiver-core`.
//!
//! A session starts with a handshake. The caller sends [`Engine::hello`] and
//! passes the receiver's reply to [`Engine::accept_hello`]. Until then every
//! other call fails with [`EngineError::NotConnected`]. Afterwards the engine
//! uses only the features both peers announced. For example, without LZ4 it
//! sends raw pixels, and without in-layer copies it sends a copied area as
//! pixels.
//!
//! Flow control: pass every [`Message::Ack`] to [`Engine::acknowledge`] and
//! check [`Engine::unacknowledged`] before producing a frame. When too many
//! frames are in flight, skip one. The next commit carries every change made
//! in the meantime, so the receiver catches up with the latest state rather
//! than working through stale ones.
//!
//! Main types: [`Engine`], its settings [`EngineConfig`], a layer's
//! [`Placement`], and [`EngineError`].
//!
//! # Example
//!
//! One frame from an engine to a receiver, with messages passed directly
//! rather than through a link (`examples/loopback.rs` uses in-memory links):
//!
//! ```
//! use vitral_engine::{Engine, EngineConfig, Placement};
//! use vitral_proto::Rect;
//! use vitral_receiver_core::Receiver;
//!
//! let mut engine = Engine::new(EngineConfig::default());
//! let mut receiver = Receiver::default();
//!
//! // Handshake: each side takes the other's `Hello`.
//! receiver.handle(engine.hello())?;
//! engine.accept_hello(&receiver.hello())?;
//!
//! // One 8 × 2 output, covered by one visible layer.
//! let pixels: Vec<u32> = (0..16).map(|i| i * 0x0001_0101).collect();
//! engine.add_output(0, 8, 2, 60_000)?;
//! engine.create_layer(1, 0, 8, 2)?;
//! engine.place_layer(1, Placement { x: 0, y: 0, z: 0, visible: true })?;
//! engine.update_layer(1, Rect::new(0, 0, 8, 2), &pixels)?;
//!
//! // The frame's messages, applied by the receiver.
//! for msg in engine.commit(0, 0)? {
//!     receiver.handle(msg)?;
//! }
//! let mut shown = Vec::new();
//! assert_eq!(receiver.present(0, &mut shown), Some((8, 2)));
//! assert_eq!(shown, pixels);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use std::collections::{BTreeMap, BTreeSet};

use vitral_codec::{copy_rect, Policy};
use vitral_proto::{caps, Message, Rect, MAX_DIMENSION};

mod blend;
mod config;
mod cursor;
mod diff;
mod encode;
mod error;
mod frames;
mod hello;
mod input;
mod layer_copy;
mod mirror;
mod output;
pub mod pen;
mod scroll;
#[cfg(test)]
mod testing;
mod tiles;
mod video;

pub use config::EngineConfig;
use diff::changed_bands;
use encode::{encode_bands, split_band, BandSlice};
pub use error::EngineError;
pub use input::InputGate;
pub use layer_copy::ScrollCopy;
use mirror::{LayerMirror, VideoState};
use scroll::detect_scroll;
pub use scroll::probe::ScrollProbe;
/// Where and how a layer is shown on its output ([`Engine::place_layer`]).
pub use vitral_proto::Placement;

/// Frame counters of one output.
#[derive(Default)]
struct Frames {
    /// Sequence number of the last commit.
    sent: u64,
    /// Highest sequence number the receiver has acknowledged.
    acked: u64,
}

/// The cursor messages the receiver last got, to send only changes.
#[derive(Default, PartialEq)]
struct CursorMirror {
    /// The last `CursorImage`, with the density it was sent at.
    image: Option<(u8, Message)>,
    /// The last `CursorMove`.
    position: Option<Message>,
    /// The last `CursorShape` name.
    shape: Option<String>,
    /// The last `Caret`.
    caret: Option<Message>,
}

/// Sender-side state of one Vitral link.
pub struct Engine {
    config: EngineConfig,
    /// Features both peers announced; `None` until the receiver's `Hello`.
    negotiated: Option<u32>,
    /// Features of the second word both peers announced (`caps::more`);
    /// `None` until the receiver's `Features`.
    negotiated_more: Option<u32>,
    outputs: BTreeMap<u16, Frames>,
    layers: BTreeMap<u32, LayerMirror>,
    cursor: CursorMirror,
    /// Messages waiting for the next commit.
    queue: Vec<Message>,
    /// What input is checked against, and what it holds down ([`InputGate`]).
    gate: InputGate,
    /// Video layers the receiver asked a key frame for.
    keyframes: BTreeSet<u32>,
    /// Capability bits of the video codecs (and 4:4:4 variants) whose
    /// encoder failed here; [`Engine::video_codec`] skips them.
    avoided: u32,
    /// Large updates may use Zstandard ([`Engine::set_compact`]).
    compact: bool,
    /// Deltas stopped for the rest of the session ([`Engine::stop_deltas`]).
    no_deltas: bool,
    /// The tiles the receiver keeps ([`tiles`]).
    tiles: tiles::TileCache,
    /// Tiles faded approximately, waiting for their exact pixels ([`blend`]).
    blends: blend::Blends,
    /// Whether an update found scrolled content since the last
    /// [`Engine::take_scrolled`].
    scrolled: bool,
    /// Diagnostics on content that changed but could not be copied
    /// ([`scroll::probe`]).
    probe: scroll::probe::Prober,
}

impl Engine {
    /// An engine with `config`, not yet connected: send [`Engine::hello`]
    /// and pass the receiver's greeting to [`Engine::accept_hello`].
    pub fn new(config: EngineConfig) -> Self {
        Self {
            config,
            negotiated: None,
            negotiated_more: None,
            outputs: BTreeMap::new(),
            layers: BTreeMap::new(),
            cursor: CursorMirror::default(),
            queue: Vec::new(),
            gate: InputGate::default(),
            keyframes: BTreeSet::new(),
            avoided: 0,
            compact: false,
            no_deltas: false,
            tiles: tiles::TileCache::default(),
            blends: blend::Blends::default(),
            scrolled: false,
            probe: Default::default(),
        }
    }

    /// The features the link may use, once the handshake is complete.
    pub fn negotiated(&self) -> Option<u32> {
        self.negotiated
    }

    /// The negotiated features, or [`EngineError::NotConnected`] before the
    /// handshake.
    fn connected(&self) -> Result<u32, EngineError> {
        self.negotiated.ok_or(EngineError::NotConnected)
    }

    /// Declares output `output`: one screen the receiver shows, `width` by
    /// `height` pixels at `refresh_mhz` millihertz.
    pub fn add_output(
        &mut self,
        output: u16,
        width: u32,
        height: u32,
        refresh_mhz: u32,
    ) -> Result<(), EngineError> {
        self.connected()?;
        check_size(width, height)?;
        if self.outputs.contains_key(&output) {
            return Err(EngineError::OutputExists(output));
        }
        self.outputs.insert(output, Frames::default());
        self.gate.add_output(output);
        self.queue.push(Message::OutputConfig {
            output,
            width,
            height,
            refresh_mhz,
        });
        Ok(())
    }

    /// Creates layer `layer` on `output`, `width` by `height` pixels. It is
    /// black and hidden until placed.
    pub fn create_layer(
        &mut self,
        layer: u32,
        output: u16,
        width: u32,
        height: u32,
    ) -> Result<(), EngineError> {
        self.connected()?;
        check_size(width, height)?;
        if !self.outputs.contains_key(&output) {
            return Err(EngineError::UnknownOutput(output));
        }
        if self.layers.contains_key(&layer) {
            return Err(EngineError::LayerExists(layer));
        }
        let pixels = vec![0; (width as usize) * (height as usize)];
        self.layers.insert(
            layer,
            LayerMirror {
                width,
                height,
                pixels,
                placement: None,
                video: None,
            },
        );
        self.queue.push(Message::LayerCreate {
            layer,
            output,
            width,
            height,
        });
        Ok(())
    }

    /// Destroys a layer, video layers included, and forgets its mirror,
    /// tiles and pending key frame request.
    pub fn destroy_layer(&mut self, layer: u32) -> Result<(), EngineError> {
        self.connected()?;
        self.layers
            .remove(&layer)
            .ok_or(EngineError::UnknownLayer(layer))?;
        self.keyframes.remove(&layer);
        self.tiles.forget_layer(layer);
        self.blends.forget_layer(layer);
        self.queue.push(Message::LayerDestroy { layer });
        Ok(())
    }

    /// Moves, restacks, shows or hides a layer. Costs nothing if unchanged.
    pub fn place_layer(&mut self, layer: u32, placement: Placement) -> Result<(), EngineError> {
        self.connected()?;
        let mirror = self
            .layers
            .get_mut(&layer)
            .ok_or(EngineError::UnknownLayer(layer))?;
        if mirror.placement == Some(placement) {
            return Ok(());
        }
        mirror.placement = Some(placement);
        let Placement { x, y, z, visible } = placement;
        self.queue.push(Message::LayerPlace {
            layer,
            x,
            y,
            z,
            visible,
        });
        Ok(())
    }

    /// Sets the pixels of `rect` in `layer` (row-major, `rect.w * rect.h`
    /// values) and returns the bounding box of the rows sent, or `None` if
    /// nothing differed.
    ///
    /// Only the pixels that differ from what the receiver already has are
    /// sent, as one update per band of changed rows. If the content moved
    /// vertically, as when an application scrolls, the receiver first copies
    /// what it already has, so only the uncovered rows are sent.
    pub fn update_layer(
        &mut self,
        layer: u32,
        rect: Rect,
        pixels: &[u32],
    ) -> Result<Option<Rect>, EngineError> {
        let negotiated = self.connected()?;
        {
            let mirror = self
                .layers
                .get_mut(&layer)
                .ok_or(EngineError::UnknownLayer(layer))?;
            if mirror.video.is_some() {
                return Err(EngineError::IsVideoLayer(layer));
            }
            if rect.is_empty() || !rect.fits_in(mirror.width, mirror.height) {
                return Err(EngineError::OutOfBounds);
            }
            let expected = rect.area() as usize;
            if pixels.len() != expected {
                return Err(EngineError::PixelCount {
                    expected,
                    found: pixels.len(),
                });
            }
        }
        let mut bands = {
            let mirror = &self.layers[&layer];
            changed_bands(&mirror.pixels, mirror.width, rect, pixels)
        };
        let Some(changed) = bands.iter().copied().reduce(Rect::union) else {
            return Ok(None);
        };
        if negotiated & caps::LAYER_COPY != 0
            && self.apply_scroll_copies(layer, rect, pixels, &bands, changed)
        {
            let mirror = &self.layers[&layer];
            bands = changed_bands(&mirror.pixels, mirror.width, rect, pixels);
            self.scrolled = true;
        }
        self.finish_layer_bands(layer, negotiated, rect, pixels, bands)
    }

    /// Searches `changed`, or failing that the largest of `bands`, for a
    /// vertical scroll. Queues a `LayerCopy` for each run found and applies
    /// it to the mirror; otherwise records a scroll probe. Returns whether
    /// any copy was queued.
    pub(crate) fn apply_scroll_copies(
        &mut self,
        layer: u32,
        rect: Rect,
        pixels: &[u32],
        bands: &[Rect],
        changed: Rect,
    ) -> bool {
        let Some(mirror) = self.layers.get_mut(&layer) else {
            return false;
        };
        let mut copies = detect_scroll(&mirror.pixels, mirror.width, rect, pixels, changed);
        if copies.is_empty() && bands.len() > 1 {
            if let Some(largest) = bands.iter().copied().max_by_key(Rect::area) {
                copies = detect_scroll(&mirror.pixels, mirror.width, rect, pixels, largest);
            }
        }
        for &(src, dst_y) in &copies {
            copy_rect(&mut mirror.pixels, mirror.width, src, src.x, dst_y);
            self.queue.push(Message::LayerCopy {
                layer,
                src,
                dst_x: src.x,
                dst_y,
            });
        }
        if copies.is_empty() {
            self.probe
                .look(&mirror.pixels, mirror.width, rect, pixels, changed);
            return false;
        }
        true
    }

    /// Sends the changed `bands` of `rect` in `layer`, whose new pixels are
    /// `pixels`, and returns the bounding box of the rows sent.
    ///
    /// In order: tiles the receiver keeps replace pixels where they match
    /// ([`tiles`]), fades replace them where a tile only faded ([`blend`]),
    /// then the remaining bands are written to the mirror and queued as
    /// encoded updates, each as a delta from what the mirror held where
    /// that is smaller.
    pub(crate) fn finish_layer_bands(
        &mut self,
        layer: u32,
        negotiated: u32,
        rect: Rect,
        pixels: &[u32],
        mut bands: Vec<Rect>,
    ) -> Result<Option<Rect>, EngineError> {
        let policy = self.policy(negotiated);
        let delta = self.delta();
        let max_update_bytes = self.config.max_update_bytes;
        let mirror = self
            .layers
            .get_mut(&layer)
            .ok_or(EngineError::UnknownLayer(layer))?;
        if negotiated & caps::TILES != 0 {
            let limit = if negotiated & caps::TILES_4K != 0 {
                vitral_proto::TILE_SLOTS_4K
            } else {
                vitral_proto::TILE_SLOTS
            };
            let held = mirror.held(layer);
            if self
                .tiles
                .apply(held, rect, pixels, &bands, limit, &mut self.queue)
            {
                bands = changed_bands(&mirror.pixels, mirror.width, rect, pixels);
            }
        }
        // Tiles faded approximately stay as the receiver has them until
        // their exact pixels are sent ([`Engine::refine`]).
        let as_shown;
        let mut pixels = pixels;
        if negotiated & caps::BLEND != 0 {
            let now = self.tiles.now;
            let faded = self.blends.apply(
                mirror.held(layer),
                (rect, pixels),
                &bands,
                now,
                &mut self.queue,
            );
            if let Some(shown) = faded.as_shown {
                as_shown = shown;
                pixels = &as_shown;
            }
            if faded.any {
                bands = changed_bands(&mirror.pixels, mirror.width, rect, pixels);
            }
        }
        let (sent, written) = mirror.write_bands(rect, pixels, bands, delta);
        let mut slices: Vec<BandSlice<'_>> = Vec::with_capacity(written.len());
        for band in &written {
            let shown = band.shown.as_deref();
            split_band(
                band.rect,
                &band.pixels,
                shown,
                max_update_bytes,
                &mut slices,
            );
        }
        encode_bands(&mut self.queue, layer, policy, &slices);
        Ok(sent)
    }
}

/// Queues `pixels` (row-major, `rect.w * rect.h` values) as one or more
/// updates, split into horizontal bands of at most `max_update_bytes`.
///
/// With `shown`, the pixels the receiver holds in `rect`, each band may go
/// as a delta from them where that is smaller.
fn queue_update(
    queue: &mut Vec<Message>,
    max_update_bytes: usize,
    policy: Policy,
    layer: u32,
    (rect, pixels): (Rect, &[u32]),
    shown: Option<&[u32]>,
) {
    let mut slices = Vec::new();
    split_band(rect, pixels, shown, max_update_bytes, &mut slices);
    encode_bands(queue, layer, policy, &slices);
}

/// Checks a layer or output size: each side 1 to [`MAX_DIMENSION`].
fn check_size(width: u32, height: u32) -> Result<(), EngineError> {
    if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
        return Err(EngineError::InvalidSize);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
