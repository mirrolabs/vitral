// SPDX-License-Identifier: AGPL-3.0-only
//! The regions of a video layer's tiles: groups of tiles that touch.

use super::Tiles;

impl Tiles {
    /// The regions of tiles that show the video, touching tiles each.
    pub(super) fn regions(&self) -> Vec<Vec<usize>> {
        self.components(&self.shown)
    }

    /// The groups of tiles `members` names that touch, sides or corners.
    pub(super) fn components(&self, members: &[bool]) -> Vec<Vec<usize>> {
        let (columns, rows) = (self.columns as usize, self.rows as usize);
        let mut seen = vec![false; members.len()];
        let mut found = Vec::new();
        for start in 0..members.len() {
            if !members[start] || seen[start] {
                continue;
            }
            seen[start] = true;
            let mut group = vec![start];
            let mut next = 0;
            while let Some(&i) = group.get(next) {
                next += 1;
                let (c, r) = (i % columns, i / columns);
                for nr in r.saturating_sub(1)..=(r + 1).min(rows - 1) {
                    for nc in c.saturating_sub(1)..=(c + 1).min(columns - 1) {
                        let j = nr * columns + nc;
                        if members[j] && !seen[j] && self.fence.joins(i, j) {
                            seen[j] = true;
                            group.push(j);
                        }
                    }
                }
            }
            group.sort_unstable();
            found.push(group);
        }
        found
    }
}
