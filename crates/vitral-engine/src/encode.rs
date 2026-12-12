// SPDX-License-Identifier: AGPL-3.0-only
//! Parallel band compression for layer updates.

use rayon::prelude::*;
use vitral_codec::Policy;
use vitral_proto::{Message, Rect};

/// Minimum uncompressed bytes across multiple bands before encoding in parallel.
const PARALLEL_BYTES: usize = 64 * 1024;

/// A slice of pixels to encode as a single `LayerUpdate`.
pub(crate) struct BandSlice<'a> {
    pub(crate) rect: Rect,
    pub(crate) pixels: &'a [u32],
    /// The pixels the receiver holds in `rect`, where the update may go as
    /// their difference (`Encoding::Delta`).
    pub(crate) shown: Option<&'a [u32]>,
}

impl BandSlice<'_> {
    /// The update of this slice to `layer`: as a delta where it has the
    /// pixels shown and the delta is smaller, plain otherwise.
    fn encode(&self, layer: u32, policy: Policy) -> Message {
        let (encoding, data) = match self.shown {
            Some(shown) => vitral_codec::encode_over(self.pixels, shown, self.rect.w, policy),
            None => vitral_codec::encode(self.pixels, self.rect.w, policy),
        };
        Message::LayerUpdate {
            layer,
            rect: self.rect,
            encoding,
            data,
        }
    }
}

/// Splits `rect` (`pixels` is row-major `rect.w * rect.h`, and so is
/// `shown` where given) into horizontal slices of at most
/// `max_update_bytes` and pushes them into `out`.
pub(crate) fn split_band<'a>(
    rect: Rect,
    pixels: &'a [u32],
    shown: Option<&'a [u32]>,
    max_update_bytes: usize,
    out: &mut Vec<BandSlice<'a>>,
) {
    let rows_per_band = (max_update_bytes / (rect.w as usize * 4)).max(1) as u32;
    let mut y = 0;
    while y < rect.h {
        let h = rows_per_band.min(rect.h - y);
        let range = (y * rect.w) as usize..((y + h) * rect.w) as usize;
        out.push(BandSlice {
            rect: Rect::new(rect.x, rect.y + y, rect.w, h),
            pixels: &pixels[range.clone()],
            shown: shown.and_then(|s| s.get(range)),
        });
        y += h;
    }
}

/// Encodes all `bands` into `Message::LayerUpdate` values in order, using
/// worker threads when the total payload is large enough.
pub(crate) fn encode_bands(
    queue: &mut Vec<Message>,
    layer: u32,
    policy: Policy,
    bands: &[BandSlice<'_>],
) {
    let total_bytes: usize = bands.iter().map(|b| b.pixels.len() * 4).sum();
    let workers = if bands.len() >= 2 && total_bytes >= PARALLEL_BYTES {
        rayon::current_num_threads().min(bands.len()).min(8)
    } else {
        1
    };

    if workers <= 1 {
        queue.extend(bands.iter().map(|band| band.encode(layer, policy)));
        return;
    }

    // On the pool's threads, started once: each part keeps its order.
    let chunk = bands.len().div_ceil(workers);
    let encoded: Vec<Vec<Message>> = bands
        .par_chunks(chunk)
        .map(|part| part.iter().map(|band| band.encode(layer, policy)).collect())
        .collect();
    for part in encoded {
        queue.extend(part);
    }
}

impl crate::Engine {
    /// Allows large updates to use Zstandard where the receiver supports
    /// it: about half the bytes of LZ4, still lossless, but slower to
    /// decode. Worth it while the link, not the receiver, is the
    /// bottleneck; otherwise LZ4 is used.
    pub fn set_compact(&mut self, compact: bool) {
        self.compact = compact;
    }

    /// Whether updates may go as their difference from the pixels the
    /// receiver holds: both peers announced `caps::more::DELTA`, and deltas
    /// were not stopped ([`Self::stop_deltas`]).
    pub(crate) fn delta(&self) -> bool {
        !self.no_deltas && self.negotiated_more() & vitral_proto::caps::more::DELTA != 0
    }

    /// Stops sending deltas for the rest of the session: the receiver was
    /// found to show other pixels than the mirror holds, and a difference
    /// added to them would keep them wrong, where plain pixels replace
    /// them. Returns whether deltas went until now.
    pub fn stop_deltas(&mut self) -> bool {
        let went = self.delta();
        self.no_deltas = true;
        went
    }
}

#[cfg(test)]
mod tests;
