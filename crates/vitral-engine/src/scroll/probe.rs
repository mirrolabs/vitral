// SPDX-License-Identifier: AGPL-3.0-only
//! Diagnostics, for the log, on large changes that look like a scroll but
//! could not be copied.
//!
//! Scrolled content is often redrawn slightly differently (text shifted by
//! a fraction of a pixel, for example), so no row matches exactly. Rows are
//! matched by their mean shade, which survives such redrawing. For the best
//! shift found, the probe counts the rows that match exactly and those that
//! match nearly (all but a few pixels within a few shades). The search costs
//! a few milliseconds, so only large areas are probed, once every [`EVERY`]
//! updates.

/// The fewest changed rows worth probing.
const LEAST_ROWS: u32 = 256;
/// One update in this many is probed.
const EVERY: u32 = 8;
/// The largest shift searched, in rows.
const FARTHEST: i64 = 400;
/// A pixel within this many shades per colour nearly matches.
const NEAR_SHADES: u32 = 8;
/// A row with at least this share of its pixels nearly matching nearly
/// matches.
const NEAR_SHARE: f32 = 0.95;

use vitral_proto::Rect;

/// The best vertical shift found for content that seemed to scroll, with
/// match counts ([`crate::Engine::take_scroll_probe`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollProbe {
    /// The shift, in rows: new row `y` came from old row `y + dy`, so a
    /// positive shift means content moved up.
    pub dy: i64,
    /// The rows that match exactly at this shift.
    pub exact: u32,
    /// The rows that match nearly at this shift, exact matches included.
    pub near: u32,
    /// The rows compared.
    pub rows: u32,
}

/// The number of updates seen, and the best probe since it was last taken.
#[derive(Default)]
pub(crate) struct Prober {
    count: u32,
    pub(crate) found: Option<ScrollProbe>,
}

impl Prober {
    /// Probes how the area `changed` moved between `mirror`, the receiver's
    /// pixels in rows of `stride`, and `new`, the pixels of `rect`. Only
    /// large areas, and one update in [`EVERY`], are probed; the probe with
    /// the most near matches is kept until taken.
    pub(crate) fn look(
        &mut self,
        mirror: &[u32],
        stride: u32,
        rect: Rect,
        new: &[u32],
        changed: Rect,
    ) {
        if changed.h < LEAST_ROWS || changed.w < 64 {
            return;
        }
        self.count = self.count.wrapping_add(1);
        if self.count % EVERY != 1 {
            return;
        }
        let Some(probe) = probe(mirror, stride, rect, new, changed) else {
            return;
        };
        if self.found.is_none_or(|f| probe.near > f.near) {
            self.found = Some(probe);
        }
    }
}

fn probe(
    mirror: &[u32],
    stride: u32,
    rect: Rect,
    new: &[u32],
    changed: Rect,
) -> Option<ScrollProbe> {
    let margin = changed.w / 8;
    let (x0, x1) = (
        (changed.x + margin) as usize,
        (changed.x + changed.w - margin) as usize,
    );
    let stride = stride as usize;
    let before = |y: usize| &mirror[y * stride + x0..y * stride + x1];
    let after = |y: usize| {
        let row = (y - rect.y as usize) * rect.w as usize;
        let x = rect.x as usize;
        &new[row + x0 - x..row + x1 - x]
    };
    let mean =
        |row: &[u32]| row.iter().map(|&p| shade(p)).sum::<u32>() as f32 / row.len().max(1) as f32;
    let (top, bottom) = (changed.y as usize, (changed.y + changed.h) as usize);
    let old: Vec<f32> = (top..bottom).map(|y| mean(before(y))).collect();
    let now: Vec<f32> = (top..bottom).map(|y| mean(after(y))).collect();
    let rows = old.len() as i64;
    // The shift whose rows' shades differ least, over at least half of them.
    let (dy, _) = (-FARTHEST.min(rows / 2)..=FARTHEST.min(rows / 2))
        .filter(|&dy| dy != 0)
        .map(|dy| {
            let pairs = (0..rows).filter(|&y| (0..rows).contains(&(y + dy)));
            let (sum, n) = pairs.fold((0.0f32, 0u32), |(s, n), y| {
                (s + (now[y as usize] - old[(y + dy) as usize]).abs(), n + 1)
            });
            (dy, sum / n.max(1) as f32)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    let (mut exact, mut near, mut compared) = (0, 0, 0);
    for y in 0..rows {
        let from = y + dy;
        if !(0..rows).contains(&from) {
            continue;
        }
        let (a, b) = (after(top + y as usize), before(top + from as usize));
        compared += 1;
        if a == b {
            exact += 1;
            near += 1;
            continue;
        }
        let close = a.iter().zip(b).filter(|&(&p, &q)| close(p, q)).count();
        if close as f32 >= a.len() as f32 * NEAR_SHARE {
            near += 1;
        }
    }
    Some(ScrollProbe {
        dy,
        exact,
        near,
        rows: compared,
    })
}

/// A pixel's shade, the sum of its colours.
fn shade(p: u32) -> u32 {
    ((p >> 16) & 0xFF) + ((p >> 8) & 0xFF) + (p & 0xFF)
}

/// True if two pixels are within [`NEAR_SHADES`] in each colour.
fn close(p: u32, q: u32) -> bool {
    [16, 8, 0]
        .iter()
        .all(|s| ((p >> s) & 0xFF).abs_diff((q >> s) & 0xFF) <= NEAR_SHADES)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page of `w` by `h` with lines of "text", scrolled by `dy` rows and
    /// drawn again `blur` shades off on its text.
    fn page(w: u32, h: u32, scroll: i64, blur: u32) -> Vec<u32> {
        (0..h as i64)
            .flat_map(|y| {
                (0..w).map(move |x| {
                    let y = (y + scroll) as u32;
                    let text = y % 14 < 9 && (x * 7 + y * 3) % 11 < 5;
                    if text {
                        0x20_20_20 + blur * 0x01_01_01
                    } else {
                        0xF0_F0_F0 - (y / 40) * 0x02_02_02
                    }
                })
            })
            .collect()
    }

    #[test]
    fn a_scroll_drawn_again_slightly_off_is_found_nearly_not_exactly() {
        let (w, h) = (400, 600);
        let rect = Rect::new(0, 0, w, h);
        let before = page(w, h, 0, 0);
        // Scrolled by 30 rows, its text a few shades off, as drawn again.
        let after = page(w, h, 30, 3);
        let mut prober = Prober::default();
        prober.look(&before, w, rect, &after, rect);
        let found = prober.found.unwrap();
        // Only the blank rows between lines of text are the same.
        assert_eq!(found.dy, 30);
        assert!(found.exact < found.rows / 2, "{found:?}");
        assert!(found.near as f32 > found.rows as f32 * 0.9, "{found:?}");
        // Scrolled exactly: every row found again as it was.
        let exact = page(w, h, 30, 0);
        let mut prober = Prober::default();
        prober.look(&before, w, rect, &exact, rect);
        let found = prober.found.unwrap();
        assert_eq!((found.dy, found.exact), (30, found.rows));
    }
}
