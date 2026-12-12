// SPDX-License-Identifier: AGPL-3.0-only
//! Dynamic Resolution Scaling (DRS) for crowded links.
//!
//! When a link stays crowded (`scale <= DOWN_SCALE` for [`DOWN_AFTER`]), a
//! large video layer (> 720p) scales its coded resolution down to 65% per
//! axis (~58% fewer pixels, 16-aligned) while keeping its display rectangle
//! and tile mask unchanged (`Message::VideoScale`). The receiver's WebGL
//! shader applies 5-tap contrast-adaptive sharpening (CAS) on the upscaled
//! texture.
//! Once the link clears (`scale >= UP_SCALE` for [`UP_AFTER`]), the encoder
//! switches back to native 1:1 resolution.

use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use rayon::prelude::*;
use vitral_engine::{Engine, Placement};
use vitral_proto::Rect;
use vitral_video::{Chroma, Encoder, EncoderConfig};

use super::{idle, tiles, warm, ReceiverVideo, Starting, VideoLayer, VideoPlace};
use crate::Result;

/// Layers with at most this many pixels (1280x720) stay at native resolution.
const MIN_PIXELS: u64 = 1280 * 720;
/// Downscale factor per axis (65% -> ~42% of coded pixels, ~58% reduction).
const SCALE_NUM: u32 = 65;
const SCALE_DEN: u32 = 100;
/// Minimum coded dimensions when downscaled.
const MIN_W: u32 = 640;
const MIN_H: u32 = 360;
/// Link bitrate scale at or below which DRS drops to 65% after [`DOWN_AFTER`].
const DOWN_SCALE: f64 = 0.45;
const DOWN_AFTER: Duration = Duration::from_secs(2);
/// Link bitrate scale at or above which DRS returns to 100% after [`UP_AFTER`].
const UP_SCALE: f64 = 0.85;
const UP_AFTER: Duration = Duration::from_secs(4);
/// Output pixel count above which downscaling fans out across Rayon threads.
const PARALLEL_PIXELS: usize = 256_000;

/// Target coded resolution for a video layer of `display` pixels.
pub(super) fn coded_size(display: (u32, u32), downscaled: bool) -> (u32, u32) {
    let (w, h) = display;
    if !downscaled || u64::from(w) * u64::from(h) <= MIN_PIXELS {
        return display;
    }
    let scaled = |dim: u32, min_dim: u32| -> u32 {
        let raw = ((u64::from(dim) * u64::from(SCALE_NUM)) / u64::from(SCALE_DEN)) as u32;
        let aligned = ((raw + 8) / 16) * 16;
        let max_even = dim & !1;
        aligned.clamp(min_dim.min(max_even), max_even).max(2) & !1
    };
    (scaled(w, MIN_W), scaled(h, MIN_H))
}

/// Hysteresis state machine deciding whether a video layer should be coded at
/// native or downscaled resolution.
#[derive(Debug, Default)]
pub(super) struct Drs {
    downscaled: bool,
    since: Option<Instant>,
}

impl Drs {
    pub(super) fn from_downscaled(downscaled: bool) -> Self {
        Self {
            downscaled,
            since: None,
        }
    }

    /// Updates DRS state for `display` at current link `scale` and returns
    /// the desired coded resolution.
    pub(super) fn update(
        &mut self,
        display: (u32, u32),
        scale: f64,
        allowed: bool,
        now: Instant,
    ) -> (u32, u32) {
        if !allowed || u64::from(display.0) * u64::from(display.1) <= MIN_PIXELS {
            self.downscaled = false;
            self.since = None;
            return display;
        }
        if !self.downscaled {
            if scale <= DOWN_SCALE {
                let began = *self.since.get_or_insert(now);
                if now.saturating_duration_since(began) >= DOWN_AFTER {
                    self.downscaled = true;
                    self.since = None;
                }
            } else {
                self.since = None;
            }
        } else if scale >= UP_SCALE {
            let began = *self.since.get_or_insert(now);
            if now.saturating_duration_since(began) >= UP_AFTER {
                self.downscaled = false;
                self.since = None;
            }
        } else {
            self.since = None;
        }
        coded_size(display, self.downscaled)
    }
}

/// Fixed-point RGB blend (`w` in `0..=256`) using SWAR without overflow.
#[inline(always)]
fn lerp_rgb(a: u32, b: u32, w: u32) -> u32 {
    let iw = 256 - w;
    let rb = (((a & 0x00FF_00FF) * iw + (b & 0x00FF_00FF) * w + 0x0080_0080) >> 8) & 0x00FF_00FF;
    let g = (((a & 0x0000_FF00) * iw + (b & 0x0000_FF00) * w + 0x0000_8000) >> 8) & 0x0000_FF00;
    0xFF00_0000 | rb | g
}

/// Precomputes source indices and 8-bit fractional weights for `dst` samples
/// mapped across `src` pixel centers.
fn axis_table(src: usize, dst: usize) -> Vec<(usize, usize, u32)> {
    let max_pos = ((src.saturating_sub(1)) as i64) * 256;
    let denom = (2 * dst) as i64;
    let src_i = src as i64;
    (0..dst)
        .map(|d| {
            let pos = (((2 * d as i64 + 1) * src_i * 256) / denom - 128).clamp(0, max_pos);
            let i0 = (pos >> 8) as usize;
            let i1 = (i0 + 1).min(src - 1);
            (i0, i1, (pos & 255) as u32)
        })
        .collect()
}

/// Downscales XRGB8888 `src` (`src_size`) into `out` (`dst_size`) using
/// fixed-point pixel-center bilinear filtering (exact 2x2 box filter at 0.5x).
pub(super) fn downsample_xrgb(
    src: &[u32],
    src_size: (u32, u32),
    dst_size: (u32, u32),
    out: &mut Vec<u32>,
) {
    let (sw, sh) = (src_size.0 as usize, src_size.1 as usize);
    let (dw, dh) = (dst_size.0 as usize, dst_size.1 as usize);
    let dst_len = dw * dh;
    out.resize(dst_len, 0);
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 || src.len() < sw * sh {
        return;
    }
    if sw == dw && sh == dh {
        out.copy_from_slice(&src[..dst_len]);
        return;
    }
    let xs = axis_table(sw, dw);
    let ys = axis_table(sh, dh);
    let fill_row = |(dy, row): (usize, &mut [u32])| {
        let (y0, y1, fy) = ys[dy];
        let r0 = &src[y0 * sw..(y0 + 1) * sw];
        let r1 = &src[y1 * sw..(y1 + 1) * sw];
        for (dst, &(x0, x1, fx)) in row.iter_mut().zip(&xs) {
            let top = lerp_rgb(r0[x0], r0[x1], fx);
            let bot = lerp_rgb(r1[x0], r1[x1], fx);
            *dst = lerp_rgb(top, bot, fy);
        }
    };
    if dst_len >= PARALLEL_PIXELS {
        out.par_chunks_exact_mut(dw).enumerate().for_each(fill_row);
    } else {
        out.chunks_exact_mut(dw).enumerate().for_each(fill_row);
    }
}

impl ReceiverVideo {
    /// Spawns a background thread warming an encoder for `area` at `coded`.
    pub(super) fn spawn_encoder(
        &mut self,
        area: Rect,
        coded: (u32, u32),
        scale: f64,
        config: EncoderConfig,
    ) -> Result<()> {
        let (ready, encoder) = mpsc::channel();
        thread::Builder::new()
            .name("encoder start".into())
            .spawn(move || {
                let _ = ready.send(warm::started(config));
            })?;
        self.starting = Some(Starting {
            area,
            coded,
            scale,
            encoder,
        });
        Ok(())
    }

    /// Swaps the running encoder for `encoder`, coding at `coded`, without
    /// destroying the layer or resetting its tile mask: the layer keeps
    /// showing until the new encoder's first picture, a key frame.
    /// `VideoScale` goes only if the coded size changed.
    ///
    /// A layer made to start again, as before, sent an empty mask in the same
    /// frame: the receiver showed the screen layer below, another window that
    /// had covered a video, for a frame or two at every change of bit rate,
    /// which GStreamer's encoders take only by a new encoder of the same size.
    pub(super) fn rescale_coded(
        &mut self,
        engine: &mut Engine,
        encoder: Encoder,
        coded: (u32, u32),
        scale: f64,
    ) -> Result<Option<Rect>> {
        let Some(layer) = &mut self.layer else {
            return Ok(None);
        };
        let resized = coded != layer.coded;
        if resized {
            engine.video_scale(self.place.layer, coded.0, coded.1)?;
        }
        layer.encoder = encoder;
        layer.coded = coded;
        layer.scale = scale;
        layer.active_scale = scale;
        (
            layer.better_since,
            layer.worse_since,
            layer.smaller_area_since,
        ) = (None, None, None);
        (layer.rekey, layer.pending) = (true, true);
        if resized {
            eprintln!(
                "{}: video scaled to {}x{} (display {}x{}) for the link",
                self.place.program, coded.0, coded.1, layer.area.w, layer.area.h
            );
        }
        Ok(None)
    }

    /// Puts a layer for `area`, encoded by `encoder` in `chroma`, in place of
    /// the old one, if any; returns the area of the old one.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn replace(
        &mut self,
        engine: &mut Engine,
        output: u16,
        area: Rect,
        coded: (u32, u32),
        encoder: Encoder,
        scale: f64,
        chroma: Chroma,
    ) -> Result<Option<Rect>> {
        let ended = self.end(engine)?.map(|old| old.union(area));
        let VideoPlace { layer, z, .. } = self.place;
        engine.create_video_layer_in(layer, output, area.w, area.h, chroma)?;
        engine.place_layer(
            layer,
            Placement {
                x: area.x as i32,
                y: area.y as i32,
                z,
                visible: false,
            },
        )?;
        if coded != (area.w, area.h) && engine.scales_video() {
            engine.video_scale(layer, coded.0, coded.1)?;
        }
        self.layer = Some(VideoLayer {
            encoder,
            area,
            coded,
            chroma,
            pending: true,
            flushing: idle::trailing(engine.masks_video()),
            started: false,
            rekey: false,
            pixels: Vec::new(),
            scaled_pixels: Vec::new(),
            drs: Drs::from_downscaled(coded != (area.w, area.h)),
            scale,
            active_scale: scale,
            better_since: None,
            worse_since: None,
            smaller_area_since: None,
            ramp: Default::default(),
            last_change: Instant::now(),
            hidden: true,
            last_sent: Instant::now(),
            refining: 0,
            tiles: engine
                .masks_video()
                .then(|| tiles::Tiles::new(area.w, area.h)),
            nv12_sync: true,
            scene: Default::default(),
        });
        Ok(ended)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coded_size_scales_large_layers_to_16_aligned_bounds() {
        assert_eq!(coded_size((2560, 1600), false), (2560, 1600));
        assert_eq!(coded_size((2560, 1600), true), (1664, 1040));
        assert_eq!(coded_size((1920, 1080), true), (1248, 704));
        assert_eq!(coded_size((3840, 2160), true), (2496, 1408));
        // 720p and smaller never downscale.
        assert_eq!(coded_size((1280, 720), true), (1280, 720));
        assert_eq!(coded_size((800, 600), true), (800, 600));
        // Odd/non-16-aligned dimensions stay <= display and even.
        let (w, h) = coded_size((1366, 768), true);
        assert!(w <= 1366 && h <= 768 && w % 2 == 0 && h % 2 == 0);
    }

    #[test]
    fn drs_hysteresis_drops_on_crowding_and_recovers_without_oscillation() {
        let t0 = Instant::now();
        let display = (2560, 1600);
        let mut drs = Drs::default();
        // Brief dip shorter than DOWN_AFTER does not trigger downscaling.
        assert_eq!(drs.update(display, 0.35, true, t0), display);
        assert_eq!(
            drs.update(display, 0.35, true, t0 + Duration::from_secs(1)),
            display
        );
        // Recovery before DOWN_AFTER resets the timer.
        assert_eq!(
            drs.update(display, 0.60, true, t0 + Duration::from_millis(1500)),
            display
        );
        // Sustained crowding triggers 65% coded size at DOWN_AFTER.
        let t1 = t0 + Duration::from_secs(2);
        assert_eq!(drs.update(display, 0.40, true, t1), display);
        assert_eq!(
            drs.update(display, 0.40, true, t1 + DOWN_AFTER),
            (1664, 1040)
        );
        // Inside the hysteresis deadband (0.45..0.85), stays downscaled.
        assert_eq!(
            drs.update(display, 0.75, true, t1 + Duration::from_secs(30)),
            (1664, 1040)
        );
        // Recovers to native only after UP_AFTER at >= UP_SCALE.
        let t2 = t1 + Duration::from_secs(31);
        assert_eq!(drs.update(display, 0.90, true, t2), (1664, 1040));
        assert_eq!(
            drs.update(display, 0.90, true, t2 + Duration::from_secs(3)),
            (1664, 1040)
        );
        assert_eq!(drs.update(display, 0.90, true, t2 + UP_AFTER), display);
        // Disabled capability immediately returns native size.
        drs.downscaled = true;
        assert_eq!(drs.update(display, 0.25, false, t2 + UP_AFTER), display);
    }

    #[test]
    fn downsample_preserves_solid_and_averages_2x2_boxes() {
        let color = 0xFF_3A_7C_D1;
        let solid = vec![color; 2560 * 1600];
        let mut out = Vec::new();
        downsample_xrgb(&solid, (2560, 1600), (1664, 1040), &mut out);
        assert_eq!(out.len(), 1664 * 1040);
        assert!(out.iter().all(|&p| p == color), "solid color drifted");

        // 2x downscale averages every 2x2 pixel block cleanly.
        let mut checker = vec![0u32; 8 * 8];
        for y in 0..8 {
            for x in 0..8 {
                checker[y * 8 + x] = if (x + y) % 2 == 0 {
                    0xFF_00_00_00
                } else {
                    0xFF_FE_FE_FE
                };
            }
        }
        downsample_xrgb(&checker, (8, 8), (4, 4), &mut out);
        assert_eq!(out.len(), 16);
        assert!(out.iter().all(|&p| p == 0xFF_7F_7F_7F));
    }
}
