// SPDX-License-Identifier: AGPL-3.0-only
//! In-layer copies (`LayerCopy`): content that moved or scrolled inside a
//! layer is copied by the receiver from what it already has, so only what
//! the move uncovered is sent.
//!
//! A sender either says where content moved ([`Engine::copy_if_moved`],
//! [`Engine::copy_within_layer`]) or lets the engine search for a vertical
//! scroll ([`Engine::copy_scrolled`]).

use vitral_codec::copy_rect;
use vitral_proto::{caps, Message, Rect};

use crate::diff::changed_bands;
use crate::{queue_update, Engine, EngineError};

/// The result of [`Engine::copy_scrolled`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollCopy {
    /// The layer already holds the given pixels; nothing was queued.
    Unchanged,
    /// No vertical scroll was found, or `LAYER_COPY` was not negotiated;
    /// nothing was queued and the mirror is unchanged.
    NotScrolled,
    /// Scrolled rows were copied, and the remaining differences, `pixels`
    /// pixels within `max_pixels`, were queued in the same frame.
    Sent { pixels: u64 },
    /// Scrolled rows were copied. The remaining differences exceed
    /// `max_pixels` and were not queued; `remaining` is their bounding box,
    /// for the caller to send afterwards.
    Partial { remaining: Option<Rect> },
}

/// The share of compared rows that must match: content that moved may also
/// change a little, as a blinking caret or a spinner inside a window does.
const MATCHING: (u32, u32) = (3, 4);
/// The interval, in rows, between the rows compared.
const SAMPLE: u32 = 4;

impl Engine {
    /// Copies `src` to (`dst_x`, `dst_y`) inside `layer` if the content
    /// really moved there, and returns whether it copied.
    ///
    /// The receiver's pixels at `src` must match `new`, the new pixels at
    /// the destination (row-major, `src.w * src.h` values), on sampled rows.
    /// The caller then updates the layer as usual, and only what the copy
    /// did not bring is sent. Nothing is copied for a receiver without
    /// in-layer copies, since sending the copied area would cost the pixels
    /// anyway.
    pub fn copy_if_moved(
        &mut self,
        layer: u32,
        src: Rect,
        dst_x: u32,
        dst_y: u32,
        new: &[u32],
    ) -> Result<bool, EngineError> {
        let negotiated = self.connected()?;
        if negotiated & caps::LAYER_COPY == 0 || (src.x, src.y) == (dst_x, dst_y) {
            return Ok(false);
        }
        let mirror = self
            .layers
            .get(&layer)
            .ok_or(EngineError::UnknownLayer(layer))?;
        let dst = Rect::new(dst_x, dst_y, src.w, src.h);
        if src.is_empty()
            || !src.fits_in(mirror.width, mirror.height)
            || !dst.fits_in(mirror.width, mirror.height)
            || new.len() != src.area() as usize
            || mirror.video.is_some()
        {
            return Ok(false);
        }
        if !same_content(&mirror.pixels, mirror.width, src, new) {
            return Ok(false);
        }
        self.copy_within_layer(layer, src, dst_x, dst_y)?;
        Ok(true)
    }

    /// Returns true if the receiver supports in-layer copies (`LayerCopy`).
    pub fn takes_layer_copy(&self) -> bool {
        self.negotiated
            .is_some_and(|caps| caps & caps::LAYER_COPY != 0)
    }

    /// Searches the new `pixels` of `rect` in `layer` for content the
    /// receiver already has, scrolled vertically, and queues copies of it.
    ///
    /// For a sender that paces large changes over several frames: call this
    /// first. If the differences left after the copies are at most
    /// `max_pixels`, they are queued in the same frame
    /// ([`ScrollCopy::Sent`]); otherwise the caller sends them
    /// ([`ScrollCopy::Partial`]).
    pub fn copy_scrolled(
        &mut self,
        layer: u32,
        rect: Rect,
        pixels: &[u32],
        max_pixels: u64,
    ) -> Result<ScrollCopy, EngineError> {
        let negotiated = self.connected()?;
        if negotiated & caps::LAYER_COPY == 0 {
            return Ok(ScrollCopy::NotScrolled);
        }
        {
            let mirror = self
                .layers
                .get(&layer)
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
        let bands = {
            let mirror = &self.layers[&layer];
            changed_bands(&mirror.pixels, mirror.width, rect, pixels)
        };
        let Some(changed) = bands.iter().copied().reduce(Rect::union) else {
            return Ok(ScrollCopy::Unchanged);
        };
        if !self.apply_scroll_copies(layer, rect, pixels, &bands, changed) {
            return Ok(ScrollCopy::NotScrolled);
        }
        self.scrolled = true;
        let remaining = {
            let mirror = &self.layers[&layer];
            changed_bands(&mirror.pixels, mirror.width, rect, pixels)
        };
        let rem_pixels: u64 = remaining.iter().map(Rect::area).sum();
        if rem_pixels <= max_pixels {
            self.finish_layer_bands(layer, negotiated, rect, pixels, remaining)?;
            return Ok(ScrollCopy::Sent { pixels: rem_pixels });
        }
        Ok(ScrollCopy::Partial {
            remaining: remaining.into_iter().reduce(Rect::union),
        })
    }

    /// Returns whether an update found scrolled content, and had the
    /// receiver copy it, since the last call. A sender uses it to tell
    /// scrolling from video.
    pub fn take_scrolled(&mut self) -> bool {
        std::mem::take(&mut self.scrolled)
    }

    /// Diagnostics, for the log, on large changes that could not be copied
    /// since the last call: the best vertical shift found and how many rows
    /// moved by it exactly or nearly ([`crate::ScrollProbe`]).
    pub fn take_scroll_probe(&mut self) -> Option<crate::ScrollProbe> {
        self.probe.found.take()
    }

    /// Copies `src` to (`dst_x`, `dst_y`) inside `layer` from the pixels the
    /// receiver already has, as for scrolling. The caller then updates only
    /// the strip that was uncovered.
    ///
    /// If the receiver does not support in-layer copies, the copied area is
    /// sent as pixels instead, so the result on screen is the same.
    pub fn copy_within_layer(
        &mut self,
        layer: u32,
        src: Rect,
        dst_x: u32,
        dst_y: u32,
    ) -> Result<(), EngineError> {
        let negotiated = self.connected()?;
        let policy = self.policy(negotiated);
        let max_update_bytes = self.config.max_update_bytes;
        let mirror = self
            .layers
            .get_mut(&layer)
            .ok_or(EngineError::UnknownLayer(layer))?;
        if mirror.video.is_some() {
            return Err(EngineError::IsVideoLayer(layer));
        }
        let dst = Rect::new(dst_x, dst_y, src.w, src.h);
        if src.is_empty()
            || !src.fits_in(mirror.width, mirror.height)
            || !dst.fits_in(mirror.width, mirror.height)
        {
            return Err(EngineError::OutOfBounds);
        }
        copy_rect(&mut mirror.pixels, mirror.width, src, dst_x, dst_y);
        if negotiated & caps::LAYER_COPY != 0 {
            self.queue.push(Message::LayerCopy {
                layer,
                src,
                dst_x,
                dst_y,
            });
        } else {
            let stride = mirror.width as usize;
            let mut moved = Vec::with_capacity(dst.area() as usize);
            for row in 0..dst.h as usize {
                let start = (dst.y as usize + row) * stride + dst.x as usize;
                moved.extend_from_slice(&mirror.pixels[start..start + dst.w as usize]);
            }
            queue_update(
                &mut self.queue,
                max_update_bytes,
                policy,
                layer,
                (dst, &moved),
                None,
            );
        }
        Ok(())
    }
}

/// Returns true if the share [`MATCHING`] of the rows of `src` in `pixels`
/// (a layer `width` wide), sampled every [`SAMPLE`] rows, equal those of
/// `new`.
fn same_content(pixels: &[u32], width: u32, src: Rect, new: &[u32]) -> bool {
    let (w, stride) = (src.w as usize, width as usize);
    let (mut compared, mut matching) = (0, 0);
    for row in (0..src.h).step_by(SAMPLE as usize) {
        let start = (src.y + row) as usize * stride + src.x as usize;
        let (Some(old), Some(moved)) = (
            pixels.get(start..start + w),
            new.get(row as usize * w..(row as usize + 1) * w),
        ) else {
            return false;
        };
        compared += 1;
        if old == moved {
            matching += 1;
        }
    }
    compared > 0 && matching * MATCHING.1 >= compared * MATCHING.0
}

#[cfg(test)]
mod tests;
