// SPDX-License-Identifier: AGPL-3.0-only
//! Faded areas (`LayerBlend`, spec §5.7b). The receiver computes the faded
//! pixels from those it holds, with the integer arithmetic of
//! [`vitral_proto::blend`], so a dimmed or brightened area costs a few bytes
//! instead of its pixels.

use vitral_proto::{blend, Rect, MAX_BLEND_ALPHA};

use crate::{Receiver, ReceiverError};

impl Receiver {
    /// Fades `rect` of `layer` by `alpha` and `beta`.
    pub(crate) fn blend_area(
        &mut self,
        layer: u32,
        rect: Rect,
        alpha: u16,
        beta: [i16; 3],
    ) -> crate::Applied {
        if alpha > MAX_BLEND_ALPHA || beta.iter().any(|b| !(-255..=255).contains(b)) {
            return Err(ReceiverError::LimitExceeded("blend"));
        }
        let l = self
            .layers
            .get_mut(&layer)
            .ok_or(ReceiverError::UnknownLayer(layer))?;
        if l.video.is_some() {
            return Err(ReceiverError::IsVideoLayer(layer));
        }
        if rect.is_empty() || !rect.fits_in(l.width, l.height) {
            return Err(ReceiverError::OutOfBounds);
        }
        for row in rect.y..rect.y + rect.h {
            let start = (row * l.width + rect.x) as usize;
            for p in &mut l.pixels[start..start + rect.w as usize] {
                *p = blend(*p, alpha, beta);
            }
        }
        if l.visible {
            let (out, x, y) = (
                l.output,
                l.x.saturating_add(rect.x as i32),
                l.y.saturating_add(rect.y as i32),
            );
            self.damage(out, x, y, rect.w, rect.h);
        }
        Ok(None)
    }
}
