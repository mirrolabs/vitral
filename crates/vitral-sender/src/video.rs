// SPDX-License-Identifier: AGPL-3.0-only
//! The video area of a screen ([`crate::motion`]), sent to one receiver as a
//! video layer, encoded by the system ([`vitral_video`]). The screen layer
//! below keeps the area's last lossless picture; when the video ends, the
//! area is sent losslessly again.
//!
//! Starting an encoder takes a while, a GPU's especially: each one starts in
//! a thread of its own (`warm`), and the layer it replaces, if any, goes on
//! until it is ready, so that no picture waits for it.

use std::sync::mpsc::{self, TryRecvError};
use std::time::Instant;

use vitral_engine::Engine;
use vitral_proto::{caps, Rect};
use vitral_video::{Acceleration, ActiveTiles, Chroma, Encoder, VideoError};

use crate::motion::intersection;
use crate::Result;
use scale::{lower_due, raise_due, scaled_config, start_scale};

mod args;
mod chroma;
mod idle;
mod ramp;
mod resolution;
mod scale;
mod steady;
mod tiles;
mod warm;
pub use args::{Video, Video444, VideoArgs, VideoCodec};
pub use idle::{report, Moving};
#[cfg(test)]
pub(crate) use tiles::sim::SimTiles;
pub use tiles::{link_caps, Released};

/// How a screen sends its video area.
#[derive(Debug, Clone, Copy)]
pub struct VideoSettings {
    /// Which encoders may be used; `None` for no video layers.
    pub acceleration: Option<Acceleration>,
    /// Pictures per second the encoder plans for.
    pub fps: u32,
    /// Tunes the video for a link whose rate and round trip vary, as a
    /// Wi-Fi link's do: a scene change goes as a key frame, and the bit
    /// rate rises by steps. The Windows and Linux desktop senders set it.
    pub steady: bool,
}

/// Where a receiver's video layer goes: its identifier, its depth among the
/// layers, and the program, for messages.
#[derive(Debug, Clone, Copy)]
pub struct VideoPlace {
    pub layer: u32,
    pub z: i16,
    pub program: &'static str,
}

/// One receiver's video layer.
pub struct VideoLayer {
    encoder: Encoder,
    pub area: Rect,
    /// Coded resolution of `encoder` (equals `area` unless DRS downscaled).
    coded: (u32, u32),
    chroma: Chroma,
    /// The area changed since its last picture was sent.
    pending: bool,
    /// Trailing still frames to send once the area stops changing: a
    /// hardware decoder's reorder queue flushes the latest picture at once
    /// instead of holding an older frame inside its buffer, and each one
    /// sharpens what stays still, so the layer hides only once its picture
    /// is as sharp as the exact one below it ([`idle::SHARPEN`]).
    flushing: u8,
    /// A key frame has been sent: the layer may take other frames.
    started: bool,
    /// A new encoder took over: its first picture goes as a key frame, and
    /// the layer, its mask and its tiles stay as they are meanwhile.
    rekey: bool,
    pixels: Vec<u32>,
    /// Reusable downscaled buffer when `coded != (area.w, area.h)`.
    scaled_pixels: Vec<u32>,
    drs: resolution::Drs,
    /// The share of its bit rate the encoder was made with
    /// ([`ReceiverVideo::follow_scaled`]), and since when the link has
    /// allowed a larger one.
    scale: f64,
    /// Current live bit-rate share after active-tile scaling.
    active_scale: f64,
    better_since: Option<Instant>,
    /// Since when the link has allowed much less than `scale`.
    worse_since: Option<Instant>,
    /// Since when active tile coverage has stayed well below `active_scale`.
    smaller_area_since: Option<Instant>,
    /// How a steady layer's bit rate follows its tiles ([`ramp`]).
    ramp: ramp::Ramp,
    /// When the area last changed, and whether the layer is hidden while it
    /// stays still, the exact picture showing below ([`idle`]).
    last_change: Instant,
    hidden: bool,
    /// When the layer last sent a frame: a hidden one sends a picture now
    /// and then, so neither its encoder nor the receiver's decoder sits
    /// idle long enough to be put to sleep ([`idle::AWAKE`]).
    last_sent: Instant,
    /// Unseen pictures of a still screen a hidden layer still sends after
    /// catching up, each sharper than the last ([`idle::REFINE`]).
    refining: u8,
    /// Where the layer shows, tile by tile, for a receiver that takes masks.
    tiles: Option<tiles::Tiles>,
    /// True when inactive tiles changed (e.g. page navigation) or newly entered
    /// `tiles.shown`, requiring one full NV12 refresh so stale previous-page
    /// pixels can never bleed across tile boundaries into the video stream.
    nv12_sync: bool,
    /// A steady layer's scene changes, which ask its next picture as a key
    /// frame ([`steady::Scene`]).
    scene: steady::Scene,
}

/// An encoder starting for an area, in a thread of its own, at a share of
/// its bit rate.
pub(super) struct Starting {
    pub(super) area: Rect,
    pub(super) coded: (u32, u32),
    pub(super) scale: f64,
    pub(super) encoder: mpsc::Receiver<std::result::Result<Encoder, VideoError>>,
}

/// A receiver's video: its layer, the encoder starting for the next one,
/// and an area no encoder could be started for, not to be tried again while
/// it lasts.
pub struct ReceiverVideo {
    place: VideoPlace,
    pub layer: Option<VideoLayer>,
    starting: Option<Starting>,
    refused: Option<Rect>,
    /// How long the last picture took to convert and to code, for `--stats`.
    pub split: Option<(std::time::Duration, std::time::Duration)>,
    /// [`VideoSettings::steady`], as last followed.
    steady: bool,
}

impl ReceiverVideo {
    pub fn new(place: VideoPlace) -> Self {
        Self {
            place,
            layer: None,
            starting: None,
            refused: None,
            split: None,
            steady: false,
        }
    }

    /// True while a video layer plays or its encoder starts.
    pub fn playing(&self) -> bool {
        self.layer.is_some() || self.starting.is_some()
    }

    /// True if a video layer may carry what moves: the sender codes video
    /// (`settings`), the receiver decodes a codec it codes, and no encoder
    /// was refused for the screen. False once every codec's encoder failed
    /// to start ([`Engine::avoid_codec`]).
    pub fn can_play(&self, engine: &Engine, settings: VideoSettings) -> bool {
        settings.acceleration.is_some() && engine.video_codec().is_some() && self.refused.is_none()
    }

    /// True while the video layer is actually visible on screen (started,
    /// unhidden, and covering at least one tile when masked). Unlike
    /// [`Self::playing`], a warm hidden layer resting at idle returns false.
    pub fn showing(&self) -> bool {
        self.layer.as_ref().is_some_and(|l| {
            l.started && !l.hidden && l.tiles.as_ref().is_none_or(|t| !t.is_empty())
        })
    }

    /// Notes that `changed` of the screen changed.
    pub fn changed(&mut self, changed: Rect) {
        if let Some(layer) = &mut self.layer {
            if intersection(layer.area, changed).is_some() {
                layer.pending = true;
                layer.flushing = idle::trailing(layer.tiles.is_some());
                layer.last_change = Instant::now();
                // If pixels outside active video tiles changed (e.g. a page
                // switch around a playing clip), force one full NV12 sync so
                // the encoder's cache never retains pixels from an older page.
                if layer
                    .tiles
                    .as_ref()
                    .is_some_and(|t| !t.covers_rect(layer.area, changed))
                {
                    layer.nv12_sync = true;
                }
            }
        }
    }

    /// Notes that the whole screen changed.
    pub fn changed_everywhere(&mut self) {
        if let Some(layer) = &mut self.layer {
            layer.pending = true;
            layer.flushing = idle::trailing(layer.tiles.is_some());
            layer.last_change = Instant::now();
            layer.nv12_sync = true;
        }
    }

    /// True if a picture of the video layer is due. A hidden layer, or a
    /// masked layer with no tiles showing video, takes one only once what
    /// changed below it has stayed still for `idle::REFRESH`: its encoder
    /// and the receiver's decoder then hold the screen as it is, so the next
    /// motion starts from a small change, not from all that changed since it
    /// rested. Encoding the whole screen for every small change while unseen
    /// cost more than it saved.
    pub fn due(&self, engine: &Engine) -> bool {
        let now = Instant::now();
        self.layer.as_ref().is_some_and(|l| {
            let quiet = l.hidden || l.tiles.as_ref().is_some_and(|t| t.is_empty());
            idle::picture_due(
                idle::Due {
                    quiet,
                    started: l.started,
                    pending: l.pending,
                    flushing: l.flushing,
                    refining: l.refining,
                    wants_keyframe: engine.wants_keyframe(self.place.layer),
                    last_change: l.last_change,
                    last_sent: l.last_sent,
                },
                now,
            )
        })
    }

    /// Makes the video layer follow `wanted`, the screen's video area now:
    /// starts an encoder for a new area, and once it is ready, puts its
    /// layer in place of the old one. Returns the area of a layer that
    /// ended, which the screen layer must send again losslessly where no
    /// layer covers it.
    pub fn follow(
        &mut self,
        engine: &mut Engine,
        output: u16,
        wanted: Option<Rect>,
        settings: VideoSettings,
    ) -> Result<Option<Rect>> {
        self.follow_scaled(engine, output, wanted, settings, 1.0)
    }

    /// Like [`Self::follow`], scaling new encoder bitrates by
    /// `bitrate_scale` (`0.25..=`[`crate::flow::FASTEST`]) for the link.
    pub fn follow_scaled(
        &mut self,
        engine: &mut Engine,
        output: u16,
        wanted: Option<Rect>,
        settings: VideoSettings,
        bitrate_scale: f64,
    ) -> Result<Option<Rect>> {
        self.follow_shared(engine, output, wanted, settings, bitrate_scale, 1.0)
    }

    /// Like [`Self::follow_scaled`], for a screen that has `share` of its
    /// link (`0..=1`, [`crate::rate::Shared`]): its video's bit rate is that
    /// share of what the link allows, so that the videos of the screens of
    /// one link share it as their frames do. 1 for a link of one screen.
    pub fn follow_shared(
        &mut self,
        engine: &mut Engine,
        output: u16,
        wanted: Option<Rect>,
        settings: VideoSettings,
        bitrate_scale: f64,
        share: f64,
    ) -> Result<Option<Rect>> {
        self.steady = settings.steady;
        let codec = engine.video_codec();
        let (Some(area), Some(acceleration), Some(codec)) = (wanted, settings.acceleration, codec)
        else {
            // No video area: the layer ends.
            self.starting = None;
            self.refused = None;
            return self.end(engine);
        };
        let share = share.clamp(scale::LEAST_SCALE, 1.0);
        let link = bitrate_scale.clamp(0.25, crate::flow::FASTEST);
        let scale = link * share;
        let now = Instant::now();
        let can_scale = engine.scales_video();
        let mut target_coded = (area.w, area.h);
        if let Some(layer) = self.layer.as_mut().filter(|l| l.area == area) {
            target_coded = layer.drs.update((area.w, area.h), scale, can_scale, now);
            if target_coded == layer.coded {
                // The same area and coded size: kept, its bit rate following the link.
                let raise = raise_due(layer.scale, &mut layer.better_since, scale, now);
                let lower = lower_due(layer.scale, &mut layer.worse_since, scale, now);
                if !raise && !lower
                    || scale::rescaled(layer, codec, settings, scale, self.place.program)
                {
                    self.starting = None;
                    return Ok(None);
                }
            }
        }
        if self.refused == Some(area) {
            return self.end(engine);
        }
        if self
            .starting
            .as_ref()
            .is_none_or(|s| s.area != area || s.coded != target_coded)
        {
            let scale = start_scale(link, self.layer.is_none()) * share;
            let config = scaled_config(
                codec,
                target_coded.0,
                target_coded.1,
                settings.fps,
                acceleration,
                scale,
            )
            .with_chroma(engine.video_chroma());
            self.spawn_encoder(area, target_coded, scale, config)?;
        }
        let Some(starting) = &self.starting else {
            return Ok(None);
        };
        let (made_at, coded) = (starting.scale, starting.coded);
        let encoder = match starting.encoder.try_recv() {
            // The old layer, if any, goes on meanwhile.
            Err(TryRecvError::Empty) => return Ok(None),
            Ok(Ok(encoder)) => encoder,
            Ok(Err(e)) => {
                let program = self.place.program;
                self.starting = None;
                // Another codec both sides take, if any, before none: a
                // graphics card may list an encoder that does not start.
                engine.avoid_codec(codec);
                if let Some(next) = engine.video_codec() {
                    say!(
                        program,
                        "the {} encoder would not start ({e}); videos go as {} instead",
                        caps::names(codec.cap()).join(""),
                        caps::names(next.cap()).join(""),
                    );
                    return Ok(None);
                }
                say!(
                    program,
                    "the video area is sent without video encoding: {e}"
                );
                self.refused = Some(area);
                return self.end(engine);
            }
            Err(TryRecvError::Disconnected) => {
                self.starting = None;
                self.refused = Some(area);
                return self.end(engine);
            }
        };
        self.starting = None;
        let Some(chroma) = chroma::layer_chroma(engine, &encoder, self.place.program) else {
            return Ok(None);
        };
        if self.layer.as_ref().is_some_and(|l| {
            l.area == area && l.chroma == chroma && (engine.scales_video() || l.coded == coded)
        }) {
            return self.rescale_coded(engine, encoder, coded, made_at);
        }
        self.replace(engine, output, area, coded, encoder, made_at, chroma)
    }

    /// Ends the video layer and forgets the encoder starting for the
    /// screen's old size: the monitor took another.
    pub fn stop(&mut self, engine: &mut Engine) -> Result<()> {
        self.end(engine)?;
        self.starting = None;
        self.refused = None;
        Ok(())
    }

    /// Ends the video layer, if there is one; returns its area.
    pub(super) fn end(&mut self, engine: &mut Engine) -> Result<Option<Rect>> {
        let Some(old) = self.layer.take() else {
            return Ok(None);
        };
        engine.destroy_layer(self.place.layer)?;
        Ok(Some(old.area))
    }

    /// Encodes and queues the video layer's picture, if one is due. `read`
    /// copies `area` of the screen into a buffer, row by row (or only the
    /// active tiles of `mask` when `Some` and the buffer is already synced);
    /// it returns false if it cannot. Returns the coded video payload bytes queued.
    pub fn send(
        &mut self,
        engine: &mut Engine,
        read: impl FnOnce(Rect, Option<ActiveTiles<'_>>, &mut Vec<u32>) -> bool,
    ) -> Result<usize> {
        if !self.due(engine) {
            return Ok(0);
        }
        let Some(layer) = &mut self.layer else {
            return Ok(0);
        };
        let was_pending = layer.pending;
        // A key frame the decoder needs: other frames before it are dropped.
        // One for a scene change is asked of the encoder, but not waited for.
        let needed = !layer.started || layer.rekey || engine.wants_keyframe(self.place.layer);
        let scene = layer.scene.take_key();
        let keyframe = needed || scene;
        scale::adjust_active_bitrate(layer, Instant::now(), self.place.program, self.steady);
        let full_res = layer.coded == (layer.area.w, layer.area.h);
        let active = (full_res && !layer.hidden && layer.started && !keyframe && !layer.nv12_sync)
            .then(|| layer.tiles.as_ref().filter(|t| !t.is_empty()))
            .flatten()
            .map(tiles::Tiles::active_tiles);
        let expected = layer.area.w as usize * layer.area.h as usize;
        if !read(
            layer.area,
            active.filter(|_| layer.pixels.len() == expected),
            &mut layer.pixels,
        ) {
            return Ok(0);
        }
        let frames = if !full_res {
            resolution::downsample_xrgb(
                &layer.pixels,
                (layer.area.w, layer.area.h),
                layer.coded,
                &mut layer.scaled_pixels,
            );
            layer
                .encoder
                .encode(&layer.scaled_pixels, keyframe)
                .unwrap_or_default()
        } else if layer.tiles.is_some() {
            let coded = layer.encoder.encode_masked(&layer.pixels, keyframe, active);
            if coded.is_ok() {
                layer.nv12_sync = false;
            }
            coded.unwrap_or_default()
        } else {
            layer
                .encoder
                .encode(&layer.pixels, keyframe)
                .unwrap_or_default()
        };
        self.split = layer.encoder.split();
        let (mut video_bytes, mut emitted) = (0usize, false);
        for frame in frames {
            // The first frame of a layer, or after a keyframe request, must be a key frame.
            if needed && !frame.keyframe {
                continue;
            }
            (layer.started, layer.rekey) = (true, layer.rekey && !frame.keyframe);
            emitted = true;
            layer.last_sent = Instant::now();
            video_bytes += frame.data.len();
            if frame.keyframe && self.steady {
                steady::key_frame(self.place.program, frame.data.len(), scene && !needed);
            }
            engine.video_frame(self.place.layer, frame.keyframe, frame.data)?;
        }
        if layer.hidden && layer.started {
            // One picture caught up with what changed: a few more of the
            // still screen sharpen it, so the layer shows again with no
            // blocks where nothing moves.
            layer.refining = if was_pending {
                idle::refine(layer.tiles.is_some())
            } else {
                layer.refining.saturating_sub(1)
            };
        }
        // A picture the encoder gave no frame for is still to send: a
        // hardware encoder asked while busy answers late, and a mask that
        // grew meanwhile would show tiles no frame was coded for.
        layer.pending = idle::pending_after(layer.started, was_pending, emitted);
        if layer.started && !was_pending {
            layer.flushing = layer.flushing.saturating_sub(1);
        }
        Ok(video_bytes)
    }

    /// The parts of `area` outside the video layer: what the screen layer
    /// sends of it.
    pub fn outside(&mut self, area: Rect) -> Vec<Rect> {
        if let Some(parts) = self.outside_tiles(area) {
            return parts;
        }
        match &self.layer {
            Some(layer) if layer.started && !layer.hidden => {
                crate::motion::without(area, layer.area)
            }
            _ => vec![area],
        }
    }
}

#[cfg(test)]
mod tests;
