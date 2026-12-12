// SPDX-License-Identifier: AGPL-3.0-only
//! Faded tiles (`caps::BLEND`, spec §5.7b), such as a dialog's shadow
//! dimming what is behind it, a selection tinting a list, or a screen
//! fading to black.
//!
//! Where the new pixels of a [`TILE`]-pixel tile equal its old ones scaled
//! by one `alpha` and offset by one `beta` per colour, the receiver fades
//! the pixels it has (`LayerBlend`) and no pixels travel. `alpha` and
//! `beta` are fitted by least squares on [`SAMPLES`] pixels of the tile,
//! then checked on every pixel.
//!
//! A desktop blends with its own arithmetic, so its faded pixels often
//! differ from the receiver's by one shade. A sender that opts in
//! ([`Engine::set_rough`]) accepts differences of up to [`ROUGH`] shades
//! while a tile changes, invisible in a picture shown for one frame, and
//! sends the exact pixels once the tile has been stable for [`SETTLE_US`]
//! ([`Engine::refine`]). Otherwise a tile is faded only where the result is
//! exact.

use std::collections::HashMap;

use vitral_proto::{blend, Message, Rect, MAX_BLEND_ALPHA, TILE};

use crate::tiles::{read, read_from, tiles_touched, write, Held};
use crate::{queue_update, Engine, EngineError};

/// The largest difference per colour, in shades, accepted while a tile
/// changes.
const ROUGH: i32 = 2;
/// How long an approximately faded tile must stay unchanged before its
/// exact pixels are sent, in microseconds.
const SETTLE_US: u64 = 50_000;
/// The number of pixels of a tile the fade is fitted on.
const SAMPLES: usize = 32;

/// Approximately faded tiles waiting for their exact pixels.
#[derive(Default)]
pub(crate) struct Blends {
    /// Differences of up to [`ROUGH`] shades are accepted until the tile
    /// settles.
    pub(crate) rough: bool,
    /// For each approximately faded tile, keyed by (layer, x, y): when it
    /// last changed, and its exact pixels.
    pending: HashMap<(u32, u32, u32), (u64, Vec<u32>)>,
}

/// What fading did in an update.
pub(crate) struct Faded {
    /// At least one tile was faded.
    pub(crate) any: bool,
    /// The update's new pixels with the approximately faded tiles replaced
    /// by what the receiver shows, for the rest of the update to compare
    /// with.
    pub(crate) as_shown: Option<Vec<u32>>,
}

impl Blends {
    /// Queues a `LayerBlend` for each whole tile of `held` inside `rect`,
    /// touched by `bands`, whose `new` pixels are a fade of the receiver's.
    /// `now` is the sender's clock, in microseconds.
    pub(crate) fn apply(
        &mut self,
        held: Held<'_>,
        (rect, new): (Rect, &[u32]),
        bands: &[Rect],
        now: u64,
        queue: &mut Vec<Message>,
    ) -> Faded {
        let Held {
            layer,
            size: (width, height),
            pixels,
        } = held;
        // A pending tile that this update covers whole takes its exact
        // pixels from the update. A tile covered in part stays pending, with
        // the covered rows' exact pixels updated from this update; dropping
        // it instead would leave its other rows approximate for good.
        self.pending.retain(|&(l, x, y), (_, exact)| {
            let tile = Rect::new(x, y, TILE, TILE);
            if l != layer || !overlaps(tile, rect) {
                return true;
            }
            if contains(rect, tile) {
                return false;
            }
            read_part(exact, tile, (rect, new));
            true
        });
        let rough = if self.rough { ROUGH } else { 0 };
        let mut faded = Faded {
            any: false,
            as_shown: None,
        };
        for (tx, ty) in tiles_touched(rect, bands, (width / TILE, height / TILE)) {
            let tile = Rect::new(tx * TILE, ty * TILE, TILE, TILE);
            let old = read(pixels, width, tile);
            let fresh = read_from(new, rect, tile);
            if old == fresh {
                continue;
            }
            let Some((alpha, beta)) = fit(&old, &fresh) else {
                continue;
            };
            let shown: Vec<u32> = old.iter().map(|&p| blend(p, alpha, beta)).collect();
            if !within(&shown, &fresh, rough) {
                continue;
            }
            queue.push(Message::LayerBlend {
                layer,
                rect: tile,
                alpha,
                beta,
            });
            write(pixels, width, tile, &shown);
            faded.any = true;
            if shown != fresh {
                let copy = faded.as_shown.get_or_insert_with(|| new.to_vec());
                write_into(copy, rect, tile, &shown);
                self.pending.insert((layer, tile.x, tile.y), (now, fresh));
            }
        }
        faded
    }

    /// Forgets the tiles of `layer`: it was removed.
    pub(crate) fn forget_layer(&mut self, layer: u32) {
        self.pending.retain(|&(l, _, _), _| l != layer);
    }
}

impl Engine {
    /// Allows tiles to be faded with differences of up to two shades per
    /// colour while they change. The sender must then call
    /// [`Engine::refine`] to send their exact pixels once they settle.
    pub fn set_rough(&mut self, rough: bool) {
        self.blends.rough = rough;
    }

    /// Returns true while the receiver shows approximately faded tiles
    /// whose exact pixels have not been sent yet.
    pub fn is_rough(&self) -> bool {
        !self.blends.pending.is_empty()
    }

    /// Queues the exact pixels of the approximately faded tiles that have
    /// settled by `now_us`, on the clock passed to [`Engine::commit`].
    /// Returns whether any were queued, in which case the caller should
    /// commit a frame.
    pub fn refine(&mut self, now_us: u64) -> Result<bool, EngineError> {
        let negotiated = self.connected()?;
        let policy = self.policy(negotiated);
        let delta = self.delta();
        let max_update_bytes = self.config.max_update_bytes;
        let due: Vec<(u32, u32, u32)> = self
            .blends
            .pending
            .iter()
            .filter(|(_, (at, _))| now_us.saturating_sub(*at) >= SETTLE_US)
            .map(|(&key, _)| key)
            .collect();
        let mut queued = false;
        for key in due {
            let Some((_, exact)) = self.blends.pending.remove(&key) else {
                continue;
            };
            let (layer, x, y) = key;
            let tile = Rect::new(x, y, TILE, TILE);
            let Some(mirror) = self.layers.get_mut(&layer) else {
                continue;
            };
            if mirror.video.is_some() || !tile.fits_in(mirror.width, mirror.height) {
                continue;
            }
            // The faded pixels the receiver holds differ from the exact ones
            // by a shade or two: a delta from them is nearly all zeros.
            let shown = delta.then(|| read(&mirror.pixels, mirror.width, tile));
            write(&mut mirror.pixels, mirror.width, tile, &exact);
            queue_update(
                &mut self.queue,
                max_update_bytes,
                policy,
                layer,
                (tile, &exact),
                shown.as_deref(),
            );
            queued = true;
        }
        Ok(queued)
    }
}

/// The fade that brings `old` closest to `new`, fitted by least squares on
/// [`SAMPLES`] pixels: one `alpha`, in 256ths, and one `beta` per colour.
/// Returns `None` if `old` is too uniform to fit, or if nothing faded.
fn fit(old: &[u32], new: &[u32]) -> Option<(u16, [i16; 3])> {
    let step = (old.len() / SAMPLES).max(1);
    let samples: Vec<(u32, u32)> = old
        .iter()
        .zip(new)
        .step_by(step)
        .map(|(&a, &b)| (a, b))
        .collect();
    let colour = |p: u32, c: usize| f64::from((p >> (16 - 8 * c)) & 0xff);
    let count = samples.len() as f64;
    let mut means = [(0.0, 0.0); 3];
    for (c, mean) in means.iter_mut().enumerate() {
        for &(a, b) in &samples {
            mean.0 += colour(a, c) / count;
            mean.1 += colour(b, c) / count;
        }
    }
    let (mut num, mut den) = (0.0, 0.0);
    for (c, &(mx, my)) in means.iter().enumerate() {
        for &(a, b) in &samples {
            let dx = colour(a, c) - mx;
            num += dx * (colour(b, c) - my);
            den += dx * dx;
        }
    }
    if den < count * 3.0 * 4.0 {
        return None;
    }
    let slope = num / den;
    let alpha = (slope * 256.0)
        .round()
        .clamp(0.0, f64::from(MAX_BLEND_ALPHA)) as u16;
    let scale = f64::from(alpha) / 256.0;
    let beta = means.map(|(mx, my)| (my - scale * mx).round().clamp(-255.0, 255.0) as i16);
    (alpha != 256 || beta != [0; 3]).then_some((alpha, beta))
}

/// Returns true if every colour of every pixel of `a` is within `shades` of
/// the same colour of the matching pixel of `b`.
fn within(a: &[u32], b: &[u32], shades: i32) -> bool {
    a.iter().zip(b).all(|(&p, &q)| {
        (0..3).all(|c| {
            let shift = 16 - 8 * c;
            (((p >> shift) & 0xff) as i32 - ((q >> shift) & 0xff) as i32).abs() <= shades
        })
    })
}

/// Writes `tile_pixels` at `tile` into `pixels`, the pixels of `rect`,
/// which contains `tile`.
fn write_into(pixels: &mut [u32], rect: Rect, tile: Rect, tile_pixels: &[u32]) {
    for (row, line) in tile_pixels.chunks_exact(tile.w as usize).enumerate() {
        let start = ((tile.y + row as u32 - rect.y) * rect.w + tile.x - rect.x) as usize;
        pixels[start..start + tile.w as usize].copy_from_slice(line);
    }
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// Returns true if `outer` contains all of `inner`.
fn contains(outer: Rect, inner: Rect) -> bool {
    outer.x <= inner.x
        && outer.y <= inner.y
        && inner.x + inner.w <= outer.x + outer.w
        && inner.y + inner.h <= outer.y + outer.h
}

/// Copies the part of `tile` that overlaps `rect` from `new` into `exact`.
/// `exact` holds the pixels of `tile` and `new` those of `rect`, row-major.
fn read_part(exact: &mut [u32], tile: Rect, (rect, new): (Rect, &[u32])) {
    let (x0, y0) = (tile.x.max(rect.x), tile.y.max(rect.y));
    let x1 = (tile.x + tile.w).min(rect.x + rect.w);
    let y1 = (tile.y + tile.h).min(rect.y + rect.h);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let w = (x1 - x0) as usize;
    for y in y0..y1 {
        let to = ((y - tile.y) * tile.w + (x0 - tile.x)) as usize;
        let from = ((y - rect.y) * rect.w + (x0 - rect.x)) as usize;
        if let (Some(to), Some(from)) = (exact.get_mut(to..to + w), new.get(from..from + w)) {
            to.copy_from_slice(from);
        }
    }
}

#[cfg(test)]
mod tests;
