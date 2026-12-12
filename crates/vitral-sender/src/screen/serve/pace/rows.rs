// SPDX-License-Identifier: AGPL-3.0-only
//! The rows of a change that a band takes ([`super::Pace`]).

use vitral_proto::Rect;

use super::{Changed, LEAST_ROWS, WHOLE};

/// The rows of `area` a band of at most `most` pixels takes: all of a
/// small change, never fewer than [`LEAST_ROWS`].
pub(super) fn band_rows(area: Rect, most: u32) -> u32 {
    let most = most.max(area.w.saturating_mul(LEAST_ROWS));
    let pixels = area.w.saturating_mul(area.h);
    if area.w == 0 || pixels <= most || pixels <= WHOLE {
        return area.h;
    }
    (most / area.w).max(1)
}

/// `unsent` as the band that goes now, around the row `focus` when there is
/// one, what lies below it and what lies above it.
pub(super) fn split(
    unsent: Changed,
    size: Option<(u32, u32)>,
    focus: Option<u32>,
    most: u32,
) -> (Changed, Changed, Changed) {
    let area = match (unsent, size) {
        (Changed::Area(r), Some(_)) => r,
        (Changed::Everything, Some((w, h))) => Rect::new(0, 0, w, h),
        (other, _) => return (other, Changed::Nothing, Changed::Nothing),
    };
    let rows = band_rows(area, most);
    if rows >= area.h {
        return (Changed::Area(area), Changed::Nothing, Changed::Nothing);
    }
    let bottom = area.y + area.h;
    let top = focus.map_or(area.y, |f| {
        f.saturating_sub(rows / 2).clamp(area.y, bottom - rows)
    });
    let part = |y0: u32, y1: u32| {
        if y1 > y0 {
            Changed::Area(Rect::new(area.x, y0, area.w, y1 - y0))
        } else {
            Changed::Nothing
        }
    };
    (
        part(top, top + rows),
        part(top + rows, bottom),
        part(area.y, top),
    )
}
