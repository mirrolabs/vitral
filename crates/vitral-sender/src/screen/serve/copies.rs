// SPDX-License-Identifier: AGPL-3.0-only
//! Windows that moved, copied by the receiver from where it has them
//! ([`crate::screen::moves`]).

use vitral_engine::ScrollCopy;
use vitral_proto::Rect;

use super::{Changed, Connected, Latest, SCREEN_LAYER};
use crate::screen::moves::{blocks, copy_of, uncovered, Moved, Seen};
use crate::Result;

/// Has the receiver copy the windows that moved since the last picture it
/// got from where they were to where they are, from what it already has; the
/// update that follows then sends only what they uncovered, and whatever the
/// copy did not bring right. A window is tried at each place it may show in
/// the picture: whole, and, where the list is in stacking order and the
/// whole copy fails, in the parts the windows above it leave visible. Notes
/// where the windows are in it, and returns where the copies went.
pub(super) fn copy_moved(c: &mut Connected, latest: &Latest, seen: &Seen) -> Result<Vec<Rect>> {
    let mut copied = Vec::new();
    let mut placed = Vec::with_capacity(seen.now.len());
    for (index, now) in seen.now.iter().enumerate() {
        let known = c.windows.iter().position(|w| w.id == now.id);
        let was = known.map(|i| c.windows[i]);
        let places = seen.places(now);
        let mut at = match was {
            // Not seen moving: the receiver has it where it was.
            Some(was) if places.iter().any(|p| (p.x, p.y) == (was.x, was.y)) => was,
            _ => *now,
        };
        let (Some(was), Some(known), Some(size)) = (was, known, c.size) else {
            placed.push(at);
            continue;
        };
        for place in &places {
            let Some(whole) = copy_of(&was, place, size) else {
                continue;
            };
            if let Some(dst) = copy(c, latest, whole)? {
                copied.push(dst);
                at = *place;
                break;
            }
            if !seen.stacked {
                continue;
            }
            // Above it where the receiver has it, and where it is now.
            let mut parts = uncovered(&was, place, &c.windows[..known], &seen.now[..index], size);
            // Where the windows decide, in blocks ([`crate::screen::moves::blocks`]).
            let aware = latest.window_aware();
            if aware {
                parts = blocks(&parts);
            }
            if parts == [whole] {
                continue;
            }
            let (before, tried) = (copied.len(), parts.len());
            for part in parts {
                copied.extend(copy(c, latest, part)?);
            }
            if copied.len() > before {
                if aware {
                    c.aware
                        .copied_in_blocks(now.id, copied.len() - before, tried);
                }
                at = *place;
                break;
            }
        }
        placed.push(at);
    }
    c.windows = placed;
    Ok(copied)
}

/// Has the receiver make the copy `m` if the engine finds it brings the
/// picture's pixels; returns where it went.
fn copy(c: &mut Connected, latest: &Latest, m: Moved) -> Result<Option<Rect>> {
    let dst = Rect::new(m.dst_x, m.dst_y, m.src.w, m.src.h);
    let read = latest.read(Some(dst), &mut c.scratch);
    if read.is_some_and(|(_, _, area)| area == dst)
        && c.receiver.engine.copy_if_moved(
            c.receiver.layer(SCREEN_LAYER),
            m.src,
            m.dst_x,
            m.dst_y,
            &c.scratch,
        )?
    {
        c.unsent = c.unsent.and(Changed::Area(dst));
        return Ok(Some(dst));
    }
    Ok(None)
}

/// Outcome of trying to satisfy a paced full-area change via vertical scroll
/// copies before band pacing runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScrollOutcome {
    /// Scroll detection did not run (already unpaced, window copied, or video active).
    Skipped,
    /// Scroll rows were copied cleanly (`pixels` uncovered pixels encoded atomically).
    Copied(u64),
    /// Scroll detection ran on a paced change and could not satisfy it atomically
    /// (no exact row shift matched, or remaining uncovered pixels still exceed budget).
    NotCopied,
}

/// Before keeping video hidden for a large paced scroll, tests window/scroll
/// copies ahead of `follow_video`: if subpixel/translucent scrolling cannot be
/// copied atomically, releases scroll video suppression on frame 1 so the warm
/// encoder carries the scroll instead of sweeping torn lossless bands.
pub(super) fn try_before_video(
    c: &mut Connected,
    latest: &Latest,
    moving: &mut crate::video::Moving,
    budget: usize,
) -> Result<Option<(Vec<Rect>, u64)>> {
    if c.size.is_none()
        || moving.starts
        || !c.video.playing()
        || !c.video.shown_areas().is_empty()
        || !c.pace.paced(c.unsent, c.size, budget)
    {
        return Ok(None);
    }
    c.exactness.reading(latest);
    let copied = copy_moved(c, latest, &latest.windows())?;
    let squeezed = c.cost.squeezed(std::time::Instant::now()) || c.receiver.link_crowded();
    c.receiver.engine.set_compact(squeezed);
    let scrolled_px = match copy_scrolled(c, latest, budget, &copied)? {
        ScrollOutcome::Copied(px) => px,
        ScrollOutcome::NotCopied => {
            if latest.scroll_not_copied() {
                let sustained = latest.video_playing();
                *moving = crate::video::Moving {
                    starts: sustained || latest.burst(),
                    goes_on: sustained || latest.going_on(),
                    hold_exact: latest.held_exact(),
                };
            }
            0
        }
        ScrollOutcome::Skipped => 0,
    };
    Ok(Some((copied, scrolled_px)))
}

/// Checks the full waiting area for vertically scrolled content before
/// [`super::pace`] slices it into horizontal bands: on a thin paced band
/// alone, shifts larger than the band cannot match and sweeping bands across a
/// live scroll stamps repeated horizontal stripes. Skipped while video covers
/// any part of the screen (where the mirror behind video tiles is older) or
/// when a window was just copied.
pub(super) fn copy_scrolled(
    c: &mut Connected,
    latest: &Latest,
    budget: usize,
    copied: &[Rect],
) -> Result<ScrollOutcome> {
    if !copied.is_empty()
        || !c.receiver.engine.takes_layer_copy()
        || !c.video.shown_areas().is_empty()
        || !c.pace.paced(c.unsent, c.size, budget)
    {
        return Ok(ScrollOutcome::Skipped);
    }
    let Some(area) = c.pace.waiting(c.unsent, c.size) else {
        return Ok(ScrollOutcome::Skipped);
    };
    let Some((width, height, read)) = latest.read(Some(area), &mut c.scratch) else {
        return Ok(ScrollOutcome::Skipped);
    };
    if c.size != Some((width, height)) || read != area {
        return Ok(ScrollOutcome::Skipped);
    }
    let max_pixels = u64::from(c.pace.most_pixels(budget));
    match c.receiver.engine.copy_scrolled(
        c.receiver.layer(SCREEN_LAYER),
        area,
        &c.scratch,
        max_pixels,
    )? {
        ScrollCopy::NotScrolled => Ok(ScrollOutcome::NotCopied),
        ScrollCopy::Unchanged => {
            if c.unsent == Changed::Everything {
                c.video.everything_went();
            }
            c.pace.clear_waiting();
            c.unsent = Changed::Nothing;
            Ok(ScrollOutcome::Copied(0))
        }
        ScrollCopy::Sent { pixels } => {
            if c.unsent == Changed::Everything {
                c.video.everything_went();
            }
            c.pace.clear_waiting();
            c.unsent = Changed::Nothing;
            Ok(ScrollOutcome::Copied(pixels))
        }
        ScrollCopy::Partial { remaining } => {
            c.pace.clear_waiting();
            c.unsent = remaining.map_or(Changed::Nothing, Changed::Area);
            Ok(ScrollOutcome::NotCopied)
        }
    }
}
