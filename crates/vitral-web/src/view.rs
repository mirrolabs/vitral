// SPDX-License-Identifier: AGPL-3.0-only
//! How the picture is shown enlarged on a small screen: while typing, about
//! the field written in, and where two fingers spread and drag it, first to
//! fill the screen without bars, then nearer. The picture fits the canvas element (`object-fit:
//! contain`); a view enlarges the element `zoom` times from its top-left
//! corner, then shifts it by (`x`, `y`) CSS pixels. Plain Rust, so it is
//! tested without a browser.

use crate::convert::shown_scale;

/// An enlarged view of the picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub zoom: f64,
    pub x: f64,
    pub y: f64,
}

impl View {
    /// The whole picture, as it fits the element.
    pub const WHOLE: View = View {
        zoom: 1.0,
        x: 0.0,
        y: 0.0,
    };

    /// The CSS transform that shows the view.
    pub fn css(&self) -> String {
        if *self == Self::WHOLE {
            return String::from("none");
        }
        format!("translate({}px, {}px) scale({})", self.x, self.y, self.zoom)
    }
}

/// Where the picture is in an element of `size` CSS pixels, before any
/// view: left, top, width, height.
fn picture(size: (f64, f64), output: (u32, u32)) -> Option<(f64, f64, f64, f64)> {
    let scale = shown_scale(size, output)?;
    let (w, h) = (f64::from(output.0) * scale, f64::from(output.1) * scale);
    Some(((size.0 - w) / 2.0, (size.1 - h) / 2.0, w, h))
}

/// `zoom` and a shift kept so that, where the enlarged picture can fill the
/// element, nothing past its edges shows; where it cannot, it is centred.
fn kept(size: (f64, f64), place: (f64, f64, f64, f64), zoom: f64, x: f64, y: f64) -> View {
    let (left, top, w, h) = place;
    let axis = |shift: f64, length: f64, start: f64, room: f64| {
        let shown = zoom * length;
        if shown <= room {
            (room - shown) / 2.0 - zoom * start
        } else {
            shift.clamp(room - zoom * (start + length), -zoom * start)
        }
    };
    View {
        zoom,
        x: axis(x, w, left, size.0),
        y: axis(y, h, top, size.1),
    }
}

/// How many CSS pixels an output pixel takes while typing: text a little
/// larger than written, to read on a small screen.
const TYPING_SIZE: f64 = 1.6;
/// Where the field written in goes across the element, as a share of its
/// width: left of the middle, so that what is typed has room on its right.
const TYPING_ACROSS: f64 = 0.4;

/// The view while typing: the output pixel `point` a little left of the
/// middle of what shows above the device's keyboard (the element's top
/// `seen` CSS pixels; the keyboard covers the rest), enlarged to
/// `TYPING_SIZE` CSS pixels for an output pixel, between 1 and `most`
/// times.
pub fn typing(
    size: (f64, f64),
    seen: f64,
    output: (u32, u32),
    point: (i32, i32),
    most: f64,
) -> Option<View> {
    let scale = shown_scale(size, output)?;
    let place = picture(size, output)?;
    let zoom = (TYPING_SIZE / scale).clamp(1.0, most.max(1.0));
    let at = (
        place.0 + (f64::from(point.0) + 0.5) * scale,
        place.1 + (f64::from(point.1) + 0.5) * scale,
    );
    let seen = seen.clamp(1.0, size.1);
    let x = size.0 * TYPING_ACROSS - zoom * at.0;
    let y = seen / 2.0 - zoom * at.1;
    // The picture fills what shows; it may go on under the keyboard.
    Some(kept((size.0, seen), place, zoom, x, y))
}

/// True if the view `v` shows the output pixel `point` away from the edges
/// of what shows above the keyboard, the element's top `seen` CSS pixels
/// (between 15 % and 85 % across, 20 % and 80 % down), where a text cursor
/// can move a while before the view must follow it.
pub fn shows_well(
    v: View,
    (size, seen): ((f64, f64), f64),
    output: (u32, u32),
    point: (i32, i32),
) -> bool {
    let (Some(scale), Some(place)) = (shown_scale(size, output), picture(size, output)) else {
        return false;
    };
    let seen = seen.clamp(1.0, size.1);
    let x = v.x + v.zoom * (place.0 + (f64::from(point.0) + 0.5) * scale);
    let y = v.y + v.zoom * (place.1 + (f64::from(point.1) + 0.5) * scale);
    (0.15..=0.85).contains(&(x / size.0)) && (0.2..=0.8).contains(&(y / seen))
}

/// The view `v` moved `by` CSS pixels, within the picture's edges.
pub fn panned(v: View, by: (f64, f64), size: (f64, f64), output: (u32, u32)) -> Option<View> {
    let place = picture(size, output)?;
    Some(kept(size, place, v.zoom, v.x + by.0, v.y + by.1))
}

/// Two fingers that were `from` (their middle, in CSS pixels of the page,
/// and the distance between them) when the view was `start`, and are now
/// `to`: the view grows as they spread, between 1 and `most` times, and the
/// point of the picture between them stays between them.
pub fn pinched(
    start: View,
    from: ((f64, f64), f64),
    to: ((f64, f64), f64),
    size: (f64, f64),
    output: (u32, u32),
    most: f64,
) -> Option<View> {
    let place = picture(size, output)?;
    let ((m0, d0), (m1, d1)) = (from, to);
    if d0 <= 0.0 || d1 <= 0.0 || start.zoom <= 0.0 {
        return None;
    }
    let zoom = (start.zoom * d1 / d0).clamp(1.0, most.max(1.0));
    // The point of the element under the fingers' middle when they started.
    let held = ((m0.0 - start.x) / start.zoom, (m0.1 - start.y) / start.zoom);
    let x = m1.0 - zoom * held.0;
    let y = m1.1 - zoom * held.1;
    Some(kept(size, place, zoom, x, y))
}

/// The zoom at which the picture fills the element, without bars.
pub fn filling(size: (f64, f64), output: (u32, u32)) -> Option<f64> {
    let (_, _, w, h) = picture(size, output)?;
    Some((size.0 / w).max(size.1 / h))
}

/// How near, as a share of the zoom, a view is taken to the whole picture
/// or to the picture filling the element, when fingers lift.
const SNAP: f64 = 0.12;

/// The view `v` once fingers lift: near the whole picture it is the whole
/// picture, near the picture filling the element it fills it exactly,
/// about the same middle.
pub fn settled(v: View, size: (f64, f64), output: (u32, u32)) -> Option<View> {
    let place = picture(size, output)?;
    let fill = filling(size, output)?;
    let zoom = if v.zoom < 1.0 + SNAP {
        return Some(View::WHOLE);
    } else if (v.zoom - fill).abs() < fill * SNAP {
        fill
    } else {
        v.zoom
    };
    let middle = (size.0 / 2.0, size.1 / 2.0);
    let held = ((middle.0 - v.x) / v.zoom, (middle.1 - v.y) / v.zoom);
    let x = middle.0 - zoom * held.0;
    let y = middle.1 - zoom * held.1;
    Some(kept(size, place, zoom, x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHONE: (f64, f64) = (800.0, 300.0);
    const DESKTOP: (u32, u32) = (1920, 1080);

    #[test]
    fn typing_brings_the_point_near() {
        let v = typing(PHONE, PHONE.1, DESKTOP, (960, 540), 3.0).unwrap();
        assert_eq!(v.zoom, 3.0, "at most three times");
        let scale = 300.0 / 1080.0;
        let left = (800.0 - 1920.0 * scale) / 2.0;
        // The middle of the desktop a little left of the element's middle.
        assert!((v.x + v.zoom * (left + 960.5 * scale) - 320.0).abs() < 1e-6);
        assert!((v.y + v.zoom * (540.5 * scale) - 150.0).abs() < 1e-6);
        // Near a corner, the picture's edges stay at the element's.
        let v = typing(PHONE, PHONE.1, DESKTOP, (0, 0), 3.0).unwrap();
        assert!((v.x + v.zoom * left).abs() < 1e-6);
        assert!(v.y.abs() < 1e-6);
        // Enlarged to more than its size, for a small screen.
        let big = typing(PHONE, PHONE.1, DESKTOP, (960, 540), 10.0).unwrap();
        assert!((big.zoom * scale - TYPING_SIZE).abs() < 1e-9);
        // A picture already shown larger than that is not enlarged.
        assert_eq!(
            typing((3840.0, 2160.0), 2160.0, DESKTOP, (5, 5), 3.0),
            Some(View::WHOLE)
        );
    }

    #[test]
    fn spreading_fingers_enlarge_about_them() {
        let middle = (400.0, 150.0);
        let v = pinched(
            View::WHOLE,
            (middle, 100.0),
            (middle, 200.0),
            PHONE,
            DESKTOP,
            6.0,
        )
        .unwrap();
        assert_eq!(v.zoom, 2.0);
        // The point between the fingers stays between them.
        assert!((v.x + 2.0 * 400.0 - 400.0).abs() < 1e-6);
        assert!((v.y + 2.0 * 150.0 - 150.0).abs() < 1e-6);
        // Dragging both fingers moves the view with them, within the edges.
        let moved = pinched(
            v,
            (middle, 100.0),
            ((450.0, 150.0), 100.0),
            PHONE,
            DESKTOP,
            6.0,
        )
        .unwrap();
        assert!((moved.x - (v.x + 50.0)).abs() < 1e-6);
        // Closing them past the whole picture stops at it.
        let closed = pinched(v, (middle, 200.0), (middle, 10.0), PHONE, DESKTOP, 6.0).unwrap();
        assert_eq!(closed.zoom, 1.0);
        assert_eq!(closed.css(), "none");
    }

    #[test]
    fn lifted_fingers_settle_on_full_screen_or_the_whole_picture() {
        let fill = filling(PHONE, DESKTOP).unwrap();
        // A phone wider than 16:9: filling it takes the width.
        assert!((fill - 800.0 / (1920.0 * 300.0 / 1080.0)).abs() < 1e-9);
        let near = View {
            zoom: fill * 1.05,
            x: 0.0,
            y: 0.0,
        };
        let v = settled(near, PHONE, DESKTOP).unwrap();
        assert_eq!(v.zoom, fill);
        let little = View {
            zoom: 1.05,
            x: 3.0,
            y: 0.0,
        };
        assert_eq!(settled(little, PHONE, DESKTOP), Some(View::WHOLE));
        let far = View {
            zoom: 3.0,
            x: -900.0,
            y: -200.0,
        };
        assert_eq!(settled(far, PHONE, DESKTOP).unwrap().zoom, 3.0);
    }

    #[test]
    fn typing_shows_the_point_above_the_keyboard() {
        // The keyboard covers the lower half: a field near the desktop's
        // bottom shows in the upper half, the picture going on below.
        let seen = PHONE.1 / 2.0;
        let v = typing(PHONE, seen, DESKTOP, (960, 1000), 6.0).unwrap();
        let scale = PHONE.1 / 1080.0;
        let y = v.y + v.zoom * (1000.5 * scale);
        assert!(
            (y - seen / 2.0).abs() < 1e-6,
            "in the middle of what shows: {y}"
        );
        assert!(shows_well(v, (PHONE, seen), DESKTOP, (960, 1000)));
        // Lines below go under the keyboard: followed.
        assert!(!shows_well(v, (PHONE, seen), DESKTOP, (960, 1060)));
    }

    #[test]
    fn a_text_cursor_is_followed_only_near_the_edges() {
        let v = typing(PHONE, PHONE.1, DESKTOP, (960, 540), 6.0).unwrap();
        assert!(shows_well(v, (PHONE, PHONE.1), DESKTOP, (960, 540)));
        assert!(
            shows_well(v, (PHONE, PHONE.1), DESKTOP, (1000, 540)),
            "a few letters on"
        );
        assert!(
            !shows_well(v, (PHONE, PHONE.1), DESKTOP, (1400, 540)),
            "near the right edge"
        );
        assert!(
            !shows_well(v, (PHONE, PHONE.1), DESKTOP, (960, 900)),
            "lines below"
        );
    }

    #[test]
    fn one_finger_moves_the_view_within_the_edges() {
        let v = View {
            zoom: 3.0,
            x: -600.0,
            y: -150.0,
        };
        let moved = panned(v, (40.0, -20.0), PHONE, DESKTOP).unwrap();
        assert_eq!((moved.x, moved.y), (-560.0, -170.0));
        let far = panned(v, (10_000.0, 10_000.0), PHONE, DESKTOP).unwrap();
        let place = picture(PHONE, DESKTOP).unwrap();
        assert!(
            (far.x + 3.0 * place.0).abs() < 1e-6,
            "stops at the left edge"
        );
        assert!(far.y.abs() < 1e-6, "stops at the top edge");
    }

    #[test]
    fn the_view_never_drifts_past_the_picture() {
        let v = View {
            zoom: 3.0,
            x: 5000.0,
            y: -5000.0,
        };
        let far = pinched(v, ((0.0, 0.0), 1.0), ((0.0, 0.0), 1.0), PHONE, DESKTOP, 6.0).unwrap();
        let place = picture(PHONE, DESKTOP).unwrap();
        assert!(
            far.x <= -3.0 * place.0 + 1e-6,
            "the picture's left edge is not inside"
        );
        assert!(far.y >= 300.0 - 3.0 * (place.1 + place.3) - 1e-6);
    }
}
