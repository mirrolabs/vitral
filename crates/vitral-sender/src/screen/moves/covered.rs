// SPDX-License-Identifier: AGPL-3.0-only
//! The part of a moved window that other windows above it leave visible,
//! where it was and where it is: only that part is copied. Where the
//! recorder says the stacking order (Windows lists its windows from the
//! topmost down), a window dragged under the taskbar or under a window kept
//! on top still has the rest of it copied, instead of the copy failing the
//! engine's check over the rows those cover.

use std::cmp::Reverse;

use vitral_proto::Rect;

use super::{copy_of, Moved, WindowRect, SMALLEST};
use crate::motion::without;

/// Left around a window above: its shadow and its antialiased edges fall
/// on the window below, differently where that one was and where it is.
/// Rows that touch them would fail the engine's comparison of the copy.
const SHADE: i64 = 24;
/// Most parts a copy is cut into: each is a message and a comparison.
const MOST_PARTS: usize = 8;
/// Most parts kept while cutting, so that many windows above cannot make
/// the cutting itself costly.
const MOST_KEPT: usize = 64;

/// The copies that bring window `was` to where `now` is, within a monitor
/// of `size`, leaving out what the windows above it covered where it was
/// (`above_was`, as the receiver has them) and what those above it cover
/// where it is (`above_now`): the largest parts first, at most
/// `MOST_PARTS`. With no window above, the one copy of [`copy_of`].
pub fn uncovered(
    was: &WindowRect,
    now: &WindowRect,
    above_was: &[WindowRect],
    above_now: &[WindowRect],
    size: (u32, u32),
) -> Vec<Moved> {
    let Some(whole) = copy_of(was, now, size) else {
        return Vec::new();
    };
    let shift = (
        i64::from(whole.dst_x) - i64::from(whole.src.x),
        i64::from(whole.dst_y) - i64::from(whole.src.y),
    );
    // Where the windows above cover the pixels copied, in the place they
    // are copied from.
    let holes = above_was
        .iter()
        .filter_map(|w| hole(w, (0, 0), size))
        .chain(above_now.iter().filter_map(|w| hole(w, shift, size)));
    let mut parts = vec![whole.src];
    for hole in holes {
        parts = parts.into_iter().flat_map(|p| without(p, hole)).collect();
        parts.retain(|p| p.w >= SMALLEST && p.h >= SMALLEST);
        if parts.len() > MOST_KEPT {
            largest_first(&mut parts, MOST_KEPT);
        }
    }
    largest_first(&mut parts, MOST_PARTS);
    parts
        .into_iter()
        .filter_map(|src| {
            Some(Moved {
                src,
                dst_x: u32::try_from(i64::from(src.x) + shift.0).ok()?,
                dst_y: u32::try_from(i64::from(src.y) + shift.1).ok()?,
            })
        })
        .collect()
}

/// Keeps the `most` largest of `parts`, largest first.
fn largest_first(parts: &mut Vec<Rect>, most: usize) {
    parts.sort_by_key(|p| Reverse(p.area()));
    parts.truncate(most);
}

/// What window `w` covers, with its shade, on a monitor of `size`, moved
/// back by `(dx, dy)`: seen from where the copied pixels come from.
fn hole(w: &WindowRect, (dx, dy): (i64, i64), (mw, mh): (u32, u32)) -> Option<Rect> {
    let left = (i64::from(w.x) - dx - SHADE).max(0);
    let top = (i64::from(w.y) - dy - SHADE).max(0);
    let right = (i64::from(w.x) - dx + i64::from(w.width) + SHADE).min(i64::from(mw));
    let bottom = (i64::from(w.y) - dy + i64::from(w.height) + SHADE).min(i64::from(mh));
    if left >= right || top >= bottom {
        return None;
    }
    Some(Rect::new(
        u32::try_from(left).ok()?,
        u32::try_from(top).ok()?,
        u32::try_from(right - left).ok()?,
        u32::try_from(bottom - top).ok()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (u32, u32) = (2560, 1600);

    fn window(id: u64, x: i32, y: i32, width: u32, height: u32) -> WindowRect {
        WindowRect {
            id,
            x,
            y,
            width,
            height,
        }
    }

    /// The pixels the copies bring, counted once each.
    fn area(copies: &[Moved]) -> u64 {
        copies.iter().map(|m| m.src.area()).sum()
    }

    #[test]
    fn with_nothing_above_it_is_the_one_copy() {
        let (was, now) = (window(1, 100, 100, 800, 600), window(1, 110, 96, 800, 600));
        assert_eq!(
            uncovered(&was, &now, &[], &[], SIZE),
            copy_of(&was, &now, SIZE).into_iter().collect::<Vec<_>>()
        );
        // Windows above that cover none of it change nothing.
        let far = [window(2, 2000, 1200, 300, 200)];
        assert_eq!(
            uncovered(&was, &now, &far, &far, SIZE),
            uncovered(&was, &now, &[], &[], SIZE)
        );
    }

    #[test]
    fn a_window_dragged_under_the_taskbar_copies_what_is_above_it() {
        // The taskbar, kept on top, across the bottom of the monitor.
        let taskbar = [window(9, 0, 1552, 2560, 48)];
        let (was, now) = (window(1, 100, 900, 800, 680), window(1, 112, 904, 800, 680));
        let copies = uncovered(&was, &now, &taskbar, &taskbar, SIZE);
        assert_eq!(copies.len(), 1);
        let m = copies[0];
        // From the window's inside, down to the taskbar's shade where it
        // was and, moved back by the drag, where it is.
        assert_eq!((m.src.x, m.src.y, m.src.w), (102, 902, 796));
        assert_eq!(m.src.y + m.src.h, 1552 - 24 - 4);
        assert_eq!((m.dst_x, m.dst_y), (114, 906));
    }

    #[test]
    fn a_window_kept_on_top_over_its_middle_leaves_the_parts_around_it() {
        let pinned = [window(5, 400, 300, 200, 200)];
        let (was, now) = (window(1, 100, 100, 800, 600), window(1, 120, 100, 800, 600));
        let copies = uncovered(&was, &now, &pinned, &pinned, SIZE);
        let whole = copy_of(&was, &now, SIZE).unwrap();
        // Above, below, left and right of what it covers at either end.
        assert_eq!(copies.len(), 4);
        let left_out = (200 + 2 * 24 + 20) * (200 + 2 * 24);
        assert_eq!(area(&copies), whole.src.area() - left_out);
        for m in &copies {
            assert_eq!(
                (m.dst_x - m.src.x, m.dst_y - m.src.y),
                (20, 0),
                "every part moves as the window"
            );
            for hole in [
                hole(&pinned[0], (0, 0), SIZE),
                hole(&pinned[0], (20, 0), SIZE),
            ] {
                assert!(crate::motion::intersection(m.src, hole.unwrap()).is_none());
            }
        }
        // Largest first.
        assert!(copies
            .windows(2)
            .all(|p| p[0].src.area() >= p[1].src.area()));
    }

    #[test]
    fn a_window_covered_where_it_goes_is_not_copied_there() {
        // A window above where the dragged one arrives, not where it was.
        let above_now = [window(5, 100, 100, 1000, 800)];
        let (was, now) = (
            window(1, 1200, 300, 400, 300),
            window(1, 300, 300, 400, 300),
        );
        assert!(uncovered(&was, &now, &[], &above_now, SIZE).is_empty());
        // Where it was is covered instead.
        let above_was = [window(5, 1150, 250, 500, 400)];
        assert!(uncovered(&was, &now, &above_was, &[], SIZE).is_empty());
    }

    #[test]
    fn many_windows_above_make_a_bounded_number_of_copies() {
        // A grid of small windows over a large one.
        let above: Vec<WindowRect> = (0..10i32)
            .flat_map(|i| (0..6i32).map(move |j| (i, j)))
            .zip(10u64..)
            .map(|((i, j), id)| window(id, 120 + i * 220, 120 + j * 230, 40, 40))
            .collect();
        let (was, now) = (window(1, 0, 0, 2400, 1500), window(1, 8, 8, 2400, 1500));
        let copies = uncovered(&was, &now, &above, &above, SIZE);
        assert!(!copies.is_empty() && copies.len() <= MOST_PARTS);
        for m in &copies {
            assert!(m.src.w >= SMALLEST && m.src.h >= SMALLEST);
        }
    }

    #[test]
    fn a_still_or_resized_window_has_no_copies() {
        let above = [window(5, 0, 0, 10, 10)];
        let w = window(1, 100, 100, 400, 300);
        assert!(uncovered(&w, &w, &above, &above, SIZE).is_empty());
        let bigger = window(1, 120, 100, 500, 300);
        assert!(uncovered(&w, &bigger, &above, &above, SIZE).is_empty());
    }

    /// A 640x400 picture: a flat background, the window `moved` at its
    /// place, patterned, and over it the window `pinned`, patterned too.
    fn picture(moved: &WindowRect, pinned: &WindowRect) -> Vec<u32> {
        let mut pixels = vec![0x0020_4060; 640 * 400];
        for (w, salt) in [(moved, 1u32), (pinned, 7u32)] {
            for y in 0..w.height {
                for x in 0..w.width {
                    let at = (w.y as u32 + y) * 640 + w.x as u32 + x;
                    pixels[at as usize] = (x * 7919 + y * 104_729 + salt) & 0x00ff_ffff;
                }
            }
        }
        pixels
    }

    #[test]
    fn the_engine_takes_the_parts_left_visible_where_it_refuses_the_whole() {
        use vitral_engine::{Engine, EngineConfig};
        use vitral_proto::{caps, Message, Role, VERSION};

        let size = (640, 400);
        let pinned = window(5, 160, 150, 140, 80);
        let (was, now) = (window(1, 100, 100, 300, 200), window(1, 112, 104, 300, 200));
        let mut engine = Engine::new(EngineConfig::default());
        engine
            .accept_hello(&Message::Hello {
                version: VERSION,
                role: Role::Receiver,
                caps: caps::ALL,
            })
            .unwrap();
        engine.add_output(0, 640, 400, 60_000).unwrap();
        engine.create_layer(1, 0, 640, 400).unwrap();
        engine
            .update_layer(1, Rect::new(0, 0, 640, 400), &picture(&was, &pinned))
            .unwrap();
        let after = picture(&now, &pinned);
        let cut = |r: Rect| -> Vec<u32> {
            (r.y..r.y + r.h)
                .flat_map(|y| after[(y * 640 + r.x) as usize..][..r.w as usize].to_vec())
                .collect()
        };
        // The window above covers most rows of the whole copy.
        let whole = copy_of(&was, &now, size).unwrap();
        let dst = |m: &Moved| Rect::new(m.dst_x, m.dst_y, m.src.w, m.src.h);
        assert!(!engine
            .copy_if_moved(1, whole.src, whole.dst_x, whole.dst_y, &cut(dst(&whole)))
            .unwrap());
        // Each part it leaves visible at both places is taken.
        let parts = uncovered(&was, &now, &[pinned], &[pinned], size);
        assert_eq!(parts.len(), 4);
        for m in &parts {
            assert!(engine
                .copy_if_moved(1, m.src, m.dst_x, m.dst_y, &cut(dst(m)))
                .unwrap());
        }
    }
}
