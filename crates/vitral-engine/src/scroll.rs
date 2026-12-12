// SPDX-License-Identifier: AGPL-3.0-only
//! Scroll detection: rows of the new pixels that the receiver already has
//! some rows higher or lower, which it can copy (`LayerCopy`) instead of
//! receiving them again.
//!
//! A page rarely scrolls alone: an animation, a video or an advertisement
//! inside it changes independently while the rest moves. So the rows that
//! moved are copied in runs, and the rows between runs go as updates; one
//! part of the page changing otherwise does not cancel the scroll. Rows are
//! compared on the middle three quarters of their width, so a scroll bar or
//! frame at the edges does not hide the scroll; the update after the copies
//! fixes the edges.

use std::collections::HashMap;

use vitral_proto::Rect;

/// The smallest changed area, in rows, worth searching for a scroll.
const MIN_ROWS: u32 = 32;
/// The fewest consecutive rows that must move together to be copied.
const MIN_RUN: usize = 16;
/// The number of candidate shifts tried, most frequent first.
const CANDIDATES: usize = 3;

/// Finds a vertical scroll inside `changed` of the layer area `rect`,
/// comparing the receiver's `mirror` (rows `stride` pixels long) with the
/// `new` pixels of `rect`.
///
/// Returns the copies that move the scrolled rows into place, in the order
/// they must be applied, each as a source area and the destination row of
/// its top. Empty if nothing scrolled.
pub(crate) fn detect_scroll(
    mirror: &[u32],
    stride: u32,
    rect: Rect,
    new: &[u32],
    changed: Rect,
) -> Vec<(Rect, u32)> {
    if changed.h < MIN_ROWS || changed.w < 16 {
        return Vec::new();
    }
    let margin = changed.w / 8;
    let rows = Rows {
        mirror,
        stride: stride as usize,
        rect,
        new,
        x0: (changed.x + margin) as usize,
        x1: (changed.x + changed.w - margin) as usize,
    };
    let Some((dy, runs)) = rows.best_shift(changed) else {
        return Vec::new();
    };
    let mut copies: Vec<(Rect, u32)> = runs
        .into_iter()
        .map(|(top, bottom)| {
            let src_y = (top as i64 + dy) as u32;
            let height = (bottom - top) as u32;
            (Rect::new(changed.x, src_y, changed.w, height), top as u32)
        })
        .collect();
    // Content moving up comes from below: the top run is copied first, so
    // that no copy overwrites the source of the next; moving down, the
    // bottom run first.
    if dy < 0 {
        copies.reverse();
    }
    copies
}

/// The rows of a changed area, as the receiver has them and as they are now,
/// cut to the columns that are compared.
struct Rows<'a> {
    mirror: &'a [u32],
    stride: usize,
    rect: Rect,
    new: &'a [u32],
    x0: usize,
    x1: usize,
}

impl Rows<'_> {
    /// Row `y` as the receiver has it.
    fn before(&self, y: usize) -> &[u32] {
        &self.mirror[y * self.stride + self.x0..y * self.stride + self.x1]
    }

    /// Row `y` as it is now.
    fn after(&self, y: usize) -> &[u32] {
        let row = (y - self.rect.y as usize) * self.rect.w as usize;
        let x = self.rect.x as usize;
        &self.new[row + self.x0 - x..row + self.x1 - x]
    }

    /// The shift most rows of `changed` moved by, with the runs of rows that
    /// moved by it: rows vote for the shift that brings an old row to them,
    /// and the best candidates are checked row by row, since repeated rows,
    /// such as the lines of a gradient, vote for wrong shifts.
    fn best_shift(&self, changed: Rect) -> Option<(i64, Vec<(usize, usize)>)> {
        let mut candidates: Vec<(i64, u32)> = self
            .votes(changed)
            .into_iter()
            .filter(|&(_, n)| n >= 4)
            .collect();
        candidates.sort_by_key(|&(dy, n)| (std::cmp::Reverse(n), dy.abs()));
        candidates
            .into_iter()
            .take(CANDIDATES)
            .map(|(dy, _)| (dy, self.runs(changed, dy)))
            .filter(|(_, runs)| !runs.is_empty())
            .max_by_key(|(_, runs)| runs.iter().map(|(top, bottom)| bottom - top).sum::<usize>())
    }

    /// For each shift, how many new rows of `changed` an old row moved to.
    /// Only rows that changed vote: a row still as it was, the same as a row
    /// above it (a border, a column, a list's stripes), found that row
    /// first, and voted for a shift of a row though nothing moved.
    fn votes(&self, changed: Rect) -> HashMap<i64, u32> {
        let rows = changed.y as usize..(changed.y + changed.h) as usize;
        let mut old: HashMap<u64, usize> = HashMap::new();
        for y in rows.clone() {
            if let Some(h) = row_hash(self.before(y)) {
                old.entry(h).or_insert(y);
            }
        }
        let mut votes: HashMap<i64, u32> = HashMap::new();
        for y in rows.filter(|&y| self.after(y) != self.before(y)) {
            if let Some(&from) = row_hash(self.after(y)).and_then(|h| old.get(&h)) {
                if from != y {
                    *votes.entry(from as i64 - y as i64).or_default() += 1;
                }
            }
        }
        votes
    }

    /// The runs, of at least [`MIN_RUN`] rows, of the rows of `changed` that
    /// moved by exactly `dy`: each its first row and the row after its last,
    /// where they are now, top first. A run of rows none of which changed,
    /// rows that repeat still, moved nothing, and is left out.
    fn runs(&self, changed: Rect, dy: i64) -> Vec<(usize, usize)> {
        let (top, bottom) = (changed.y as i64, (changed.y + changed.h) as i64);
        let (from, to) = (top.max(top - dy) as usize, bottom.min(bottom - dy) as usize);
        let mut runs = Vec::new();
        // The first row of the run going on, and whether a row of it changed.
        let mut start: Option<(usize, bool)> = None;
        let end = |runs: &mut Vec<(usize, usize)>, (s, moved): (usize, bool), y: usize| {
            if moved && y - s >= MIN_RUN {
                runs.push((s, y));
            }
        };
        for y in from..to {
            if self.after(y) == self.before((y as i64 + dy) as usize) {
                let changed = self.after(y) != self.before(y);
                let run = start.get_or_insert((y, false));
                run.1 |= changed;
            } else if let Some(run) = start.take() {
                end(&mut runs, run, y);
            }
        }
        if let Some(run) = start {
            end(&mut runs, run, to);
        }
        runs
    }
}

/// A hash of a row; `None` for a row of one colour, which matches
/// everywhere and proves nothing.
fn row_hash(row: &[u32]) -> Option<u64> {
    if row.iter().all(|&p| p == row[0]) {
        return None;
    }
    Some(row.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &p| {
        (h ^ u64::from(p)).wrapping_mul(0x0000_0100_0000_01b3)
    }))
}

pub(crate) mod probe;
#[cfg(test)]
mod tests;
