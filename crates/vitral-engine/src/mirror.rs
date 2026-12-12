// SPDX-License-Identifier: AGPL-3.0-only
//! The engine's mirror of a layer, and read access to it.
//!
//! A sender compares the mirror with its screen to find what the receiver
//! is missing ([`Engine::mirrored`]).

use vitral_proto::Rect;

use crate::{tiles, Engine, Placement};

/// What the engine knows of a video layer.
pub(crate) struct VideoState {
    /// A key frame was sent since the layer was created or rescaled; until
    /// then, frames must be key frames.
    pub(crate) started: bool,
}

/// The engine's copy of one layer as the receiver holds it.
pub(crate) struct LayerMirror {
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// The receiver's pixels, row-major; empty for a video layer.
    pub(crate) pixels: Vec<u32>,
    /// The last placement sent; `None` until the layer is placed.
    pub(crate) placement: Option<Placement>,
    /// `Some` for a video layer.
    pub(crate) video: Option<VideoState>,
}

/// A band written into the mirror ([`LayerMirror::write_bands`]).
pub(crate) struct WrittenBand {
    pub(crate) rect: Rect,
    /// The band's new pixels, row-major.
    pub(crate) pixels: Vec<u32>,
    /// The pixels the receiver held in the band before, where asked for.
    pub(crate) shown: Option<Vec<u32>>,
}

impl LayerMirror {
    /// This layer's size and pixels, for [`tiles`] and [`blend`](crate::blend).
    pub(crate) fn held(&mut self, layer: u32) -> tiles::Held<'_> {
        tiles::Held {
            layer,
            size: (self.width, self.height),
            pixels: &mut self.pixels,
        }
    }

    /// Writes `bands` of `rect`, whose new pixels are `pixels`, into the
    /// mirror. Returns their bounding box and each band with its pixels,
    /// row-major, and with `keep_shown`, the pixels it replaced.
    pub(crate) fn write_bands(
        &mut self,
        rect: Rect,
        pixels: &[u32],
        bands: Vec<Rect>,
        keep_shown: bool,
    ) -> (Option<Rect>, Vec<WrittenBand>) {
        let stride = self.width as usize;
        let mut sent: Option<Rect> = None;
        let mut band_pixels = Vec::with_capacity(bands.len());
        for band in bands {
            let mut sub = Vec::with_capacity(band.area() as usize);
            let mut shown = keep_shown.then(|| Vec::with_capacity(band.area() as usize));
            for row in 0..band.h {
                let src_y = (band.y - rect.y + row) as usize;
                let src_x = (band.x - rect.x) as usize;
                let src = &pixels[src_y * rect.w as usize + src_x..][..band.w as usize];
                let dst_start = (band.y + row) as usize * stride + band.x as usize;
                let dst = &mut self.pixels[dst_start..dst_start + band.w as usize];
                if let Some(shown) = &mut shown {
                    shown.extend_from_slice(dst);
                }
                dst.copy_from_slice(src);
                sub.extend_from_slice(src);
            }
            sent = Some(sent.map_or(band, |s| s.union(band)));
            band_pixels.push(WrittenBand {
                rect: band,
                pixels: sub,
                shown,
            });
        }
        (sent, band_pixels)
    }
}

impl Engine {
    /// Copies the pixels the receiver holds in `rect` of `layer` into `out`,
    /// row-major, and returns true.
    ///
    /// Returns false, leaving `out` unchanged, for an unknown layer, a
    /// video layer, or a `rect` that is empty or outside the layer.
    pub fn mirrored(&self, layer: u32, rect: Rect, out: &mut Vec<u32>) -> bool {
        let Some(mirror) = self.layers.get(&layer) else {
            return false;
        };
        if mirror.video.is_some() || rect.is_empty() || !rect.fits_in(mirror.width, mirror.height) {
            return false;
        }
        let (stride, w) = (mirror.width as usize, rect.w as usize);
        out.clear();
        for row in rect.y..rect.y + rect.h {
            let from = row as usize * stride + rect.x as usize;
            out.extend_from_slice(&mirror.pixels[from..from + w]);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Engine, EngineConfig};
    use vitral_proto::{caps, Message, Role, VERSION};

    #[test]
    fn the_mirror_reads_back_what_was_sent() {
        let mut e = Engine::new(EngineConfig::default());
        let hello = Message::Hello {
            version: VERSION,
            role: Role::Receiver,
            caps: caps::ALL,
        };
        e.accept_hello(&hello).unwrap();
        e.add_output(0, 4, 4, 60_000).unwrap();
        e.create_layer(1, 0, 4, 4).unwrap();
        let pixels: Vec<u32> = (0..16).collect();
        e.update_layer(1, Rect::new(0, 0, 4, 4), &pixels).unwrap();
        let mut out = Vec::new();
        assert!(e.mirrored(1, Rect::new(1, 2, 2, 2), &mut out));
        assert_eq!(out, vec![9, 10, 13, 14]);
        assert!(
            !e.mirrored(1, Rect::new(3, 3, 2, 2), &mut out),
            "outside the layer"
        );
        assert!(
            !e.mirrored(7, Rect::new(0, 0, 1, 1), &mut out),
            "no such layer"
        );
    }
}
