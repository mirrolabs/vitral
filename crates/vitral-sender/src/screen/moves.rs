// SPDX-License-Identifier: AGPL-3.0-only
//! Windows that moved between two pictures of a screen: the part of each
//! that the receiver can copy from where it was to where it is.

use vitral_proto::Rect;

use crate::motion::{intersection, without};

mod blocks;
pub(crate) use blocks::blocks;
mod covered;
pub use covered::uncovered;

/// A window on the recorded monitor, as the system places it: an
/// identifier that stays while the window lives, and its rectangle in the
/// monitor's pixels, which may reach past the monitor's edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowRect {
    pub id: u64,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// What moved: copy `src` to (`dst_x`, `dst_y`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moved {
    pub src: Rect,
    pub dst_x: u32,
    pub dst_y: u32,
}

/// Left out at each edge of a window: antialiased edges, which may blend
/// with what is behind. Rounded corners and shadows are outside the rows
/// compared or are fixed by the update that follows the copy.
const MARGIN: i32 = 2;
/// Smaller moved parts are not worth a copy.
const SMALLEST: u32 = 16;

/// Where the windows were seen for the last picture: listed just after it
/// was taken, and for the picture before. A window that moves while the
/// picture is taken may show at either place.
#[derive(Debug, Clone, Default)]
pub struct Seen {
    pub now: Vec<WindowRect>,
    pub before: Vec<WindowRect>,
    /// The lists are in stacking order, the topmost window first: a window
    /// is covered only by those before it ([`uncovered`]).
    pub stacked: bool,
    /// The sender lets the windows decide where the video shows
    /// ([`crate::screen::Latest::set_window_aware`]); kept as lists come.
    pub aware: bool,
    /// The windows of `now` that are the system's shell, as a taskbar or
    /// the desktop, which never show the video
    /// ([`crate::screen::Latest::set_stacked_windows_with_classes`]).
    pub shell: Vec<u64>,
    /// The class of each window of `now` whose class the recorder reads,
    /// for the log.
    pub classes: Vec<WindowClass>,
}

/// What the system names a listed window: its class, and whether it is a
/// surface of the shell that never shows the video, as a taskbar or the
/// desktop.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WindowClass {
    pub id: u64,
    pub class: String,
    pub shell: bool,
}

impl Seen {
    /// The class of window `id`, if the recorder read it.
    pub fn class(&self, id: u64) -> Option<&str> {
        self.classes
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.class.as_str())
    }
}

impl Seen {
    /// Where the window `now` may show in the picture: where it is listed
    /// now, then where it was listed before, if elsewhere.
    pub fn places(&self, now: &WindowRect) -> Vec<WindowRect> {
        let before = self.before.iter().find(|w| w.id == now.id && w != &now);
        std::iter::once(*now).chain(before.copied()).collect()
    }
}

/// The copy that brings window `was` to where `now` is, if it kept its
/// size and moved, within a monitor of `size`: the part of its inside that
/// is on the monitor at both ends.
pub fn copy_of(was: &WindowRect, now: &WindowRect, size: (u32, u32)) -> Option<Moved> {
    if was.id != now.id
        || (was.width, was.height) != (now.width, now.height)
        || (was.x, was.y) == (now.x, now.y)
    {
        return None;
    }
    shifted(was, (now.x - was.x, now.y - was.y), size)
}

/// The copy that moves the inside of `was` by `(dx, dy)`, kept on a
/// monitor of `size` at both ends.
fn shifted(was: &WindowRect, (dx, dy): (i32, i32), (w, h): (u32, u32)) -> Option<Moved> {
    let (w, h) = (i32::try_from(w).ok()?, i32::try_from(h).ok()?);
    let width = i32::try_from(was.width).ok()?;
    let height = i32::try_from(was.height).ok()?;
    // The inside of the window, where it was.
    let (mut left, mut top) = (was.x + MARGIN, was.y + MARGIN);
    let (mut right, mut bottom) = (was.x + width - MARGIN, was.y + height - MARGIN);
    // On the monitor where it was and where it is.
    left = left.max(0).max(-dx);
    top = top.max(0).max(-dy);
    right = right.min(w).min(w - dx);
    bottom = bottom.min(h).min(h - dy);
    let (cw, ch) = (
        u32::try_from(right - left).ok()?,
        u32::try_from(bottom - top).ok()?,
    );
    if cw < SMALLEST || ch < SMALLEST {
        return None;
    }
    Some(Moved {
        src: Rect::new(u32::try_from(left).ok()?, u32::try_from(top).ok()?, cw, ch),
        dst_x: u32::try_from(left + dx).ok()?,
        dst_y: u32::try_from(top + dy).ok()?,
    })
}

/// `area` cut along the edges of `copied`, the places the receiver copied
/// windows to: the parts inside and around each are compared and sent
/// apart, so that what a copy uncovered on one side and what it left out on
/// the other do not make one band as wide as the window.
pub fn split(area: Rect, copied: &[Rect]) -> Vec<Rect> {
    copied.iter().fold(vec![area], |parts, &hole| {
        parts
            .into_iter()
            .flat_map(|part| match intersection(part, hole) {
                Some(inside) => {
                    let mut cut = without(part, hole);
                    cut.push(inside);
                    cut
                }
                None => vec![part],
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: u64, x: i32, y: i32) -> WindowRect {
        WindowRect {
            id,
            x,
            y,
            width: 200,
            height: 100,
        }
    }

    #[test]
    fn a_dragged_window_moves_its_inside() {
        let m = copy_of(&window(1, 100, 100), &window(1, 130, 90), (1920, 1080));
        assert_eq!(
            m,
            Some(Moved {
                src: Rect::new(102, 102, 196, 96),
                dst_x: 132,
                dst_y: 92,
            })
        );
    }

    #[test]
    fn still_resized_and_other_windows_move_nothing() {
        let size = (1920, 1080);
        assert_eq!(copy_of(&window(1, 10, 10), &window(1, 10, 10), size), None);
        let mut bigger = window(1, 0, 0);
        bigger.width = 300;
        assert_eq!(copy_of(&window(1, 50, 50), &bigger, size), None);
        assert_eq!(copy_of(&window(1, 50, 50), &window(2, 0, 0), size), None);
    }

    #[test]
    fn a_window_that_moved_while_listed_may_show_at_either_place() {
        let seen = Seen {
            now: vec![window(1, 40, 0), window(2, 0, 0)],
            before: vec![window(1, 30, 0), window(2, 0, 0)],
            stacked: false,
            aware: false,
            ..Seen::default()
        };
        assert_eq!(
            seen.places(&seen.now[0]),
            [window(1, 40, 0), window(1, 30, 0)]
        );
        assert_eq!(seen.places(&seen.now[1]), [window(2, 0, 0)]);
    }

    #[test]
    fn an_area_is_cut_around_a_copy_and_covers_the_same_pixels() {
        let area = Rect::new(0, 0, 100, 100);
        let parts = split(area, &[Rect::new(20, 30, 40, 50)]);
        assert_eq!(parts.len(), 5);
        assert_eq!(parts.iter().map(|r| r.area()).sum::<u64>(), area.area());
        assert_eq!(split(area, &[Rect::new(200, 0, 10, 10)]), [area]);
    }

    #[test]
    fn a_window_partly_off_the_monitor_moves_what_stays_on_it() {
        // Dragged left past the edge: only what is on the monitor at both
        // ends is copied.
        let m = copy_of(&window(1, 0, 0), &window(1, -50, 0), (1920, 1080));
        assert_eq!(
            m,
            Some(Moved {
                src: Rect::new(50, 2, 148, 96),
                dst_x: 0,
                dst_y: 2,
            })
        );
        // Entirely off the monitor: nothing.
        assert_eq!(
            copy_of(&window(1, 0, 0), &window(1, -400, 0), (1920, 1080)),
            None
        );
    }
}
