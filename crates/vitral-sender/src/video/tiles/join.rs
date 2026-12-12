// SPDX-License-Identifier: AGPL-3.0-only
//! Rectangles of tiles joined as they are found, row by row.

use vitral_proto::Rect;

/// Adds `r` to `parts`: joined to the last one if it continues its row,
/// then that row to the one above it if they line up.
pub(super) fn push(parts: &mut Vec<Rect>, r: Rect) {
    match parts.last_mut() {
        Some(last) if last.y == r.y && last.h == r.h && last.x + last.w == r.x => last.w += r.w,
        _ => parts.push(r),
    }
    let Some(&row) = parts.last() else {
        return;
    };
    let count = parts.len();
    let above = parts[..count - 1]
        .iter()
        .position(|p| p.x == row.x && p.w == row.w && p.y + p.h == row.y);
    if let Some(i) = above {
        parts[i].h += row.h;
        parts.pop();
    }
}
