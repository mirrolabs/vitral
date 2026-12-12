// SPDX-License-Identifier: AGPL-3.0-only
//! A finger's tremble kept out of a tap, for fingers sent as they are to a
//! computer that takes them as a touch screen (the page's fingers).
//!
//! A desktop shown on a phone is small: on a phone that shows a 2340-pixel
//! monitor 832 CSS pixels wide, a fingertip that rolls 8 CSS pixels while it
//! taps moves 22 pixels of the desktop. Programs take a contact that moved
//! past their own slop (15 pixels at 100 % in Chrome, scaled with the
//! monitor) as the start of a drag, not a tap: a tab of a browser's tab
//! strip is dragged instead of chosen, and nothing happens. So, as a phone
//! does for its own programs, a finger is said to stay where it touched
//! while it stays within [`TAP_SLOP`] CSS pixels of there.
//!
//! Past the slop the finger does not jump to where it is: over the next
//! [`TAP_SLOP`] it is said to go twice as fast as it does, from where it
//! touched, and from twice the slop on it is where it is, for good. So a
//! drag, a scroll or a pinch starts smoothly, and a tap that rolled a little
//! past the slop still moves less than the programs' own.

/// How far a finger may tremble, in CSS pixels, and still be where it
/// touched: the touch slop of a phone (8 dp, a CSS pixel each).
pub const TAP_SLOP: f64 = 8.0;

/// A finger that touched, and whether it went past the slop and caught up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Still {
    /// Where it touched, in output pixels.
    down: (i32, i32),
    /// True once it is where it is, for good.
    free: bool,
}

impl Still {
    /// A finger that touched the output at `down`.
    pub fn new(down: (i32, i32)) -> Self {
        Self { down, free: false }
    }

    /// Where to say the finger is, now that it is at `at` on the output,
    /// shown at `scale` CSS pixels an output pixel (zoom included): where it
    /// touched while within [`TAP_SLOP`] of there; then catching up with
    /// it; from twice the slop on, `at`. Without a scale to measure with, it
    /// is where it is.
    pub fn place(&mut self, at: (i32, i32), scale: Option<f64>) -> (i32, i32) {
        if self.free || at == self.down {
            return at;
        }
        let Some(scale) = scale.filter(|s| s.is_finite() && *s > 0.0) else {
            self.free = true;
            return at;
        };
        let (dx, dy) = (f64::from(at.0 - self.down.0), f64::from(at.1 - self.down.1));
        // How far it went, in CSS pixels.
        let went = dx.hypot(dy) * scale;
        if went <= TAP_SLOP {
            return self.down;
        }
        if went >= 2.0 * TAP_SLOP {
            self.free = true;
            return at;
        }
        // From nothing at the slop to all of it at twice the slop.
        let part = 2.0 * (went - TAP_SLOP) / went;
        let step = |from: i32, d: f64| from.saturating_add((d * part).round() as i32);
        (step(self.down.0, dx), step(self.down.1, dy))
    }

    /// True once the finger is where it is, for good.
    pub fn free(&self) -> bool {
        self.free
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 832 CSS pixels for 2340 output pixels: the phone of a real test.
    const PHONE: f64 = 832.0 / 2340.0;

    fn css(a: (i32, i32), b: (i32, i32), scale: f64) -> f64 {
        f64::from(a.0 - b.0).hypot(f64::from(a.1 - b.1)) * scale
    }

    #[test]
    fn a_trembling_finger_stays_where_it_touched() {
        let mut s = Still::new((4118, 42));
        // 18, 14 and 22 output pixels: under 8 CSS pixels each.
        assert_eq!(s.place((4130, 56), Some(PHONE)), (4118, 42));
        assert_eq!(s.place((4104, 42), Some(PHONE)), (4118, 42));
        assert_eq!(s.place((4118, 64), Some(PHONE)), (4118, 42));
        assert_eq!(s.place((4118, 42), Some(PHONE)), (4118, 42));
        assert!(!s.free());
    }

    #[test]
    fn a_tap_that_rolled_past_the_slop_moves_less_than_programs_take_as_a_drag() {
        // The tap of a real test that moved 33 output pixels (11.7 CSS
        // pixels): Chrome on a monitor at 175 % starts a drag past 26.
        let mut s = Still::new((3960, 47));
        let said = s.place((3958, 80), Some(PHONE));
        let moved = css(said, (3960, 47), 1.0);
        assert!(moved > 0.0 && moved < 26.0, "{said:?} moved {moved}");
        assert!(!s.free());
    }

    #[test]
    fn past_the_slop_a_finger_catches_up_without_a_jump_then_goes_where_it_is() {
        let mut s = Still::new((100, 100));
        let mut last = 0.0;
        // Along a line, a pixel at a time: what is said never goes back,
        // never jumps, and reaches the finger at twice the slop.
        for x in 101..=160 {
            let said = s.place((x, 100), Some(PHONE));
            let moved = css(said, (100, 100), 1.0);
            assert!(moved >= last && moved - last <= 3.0, "at {x}: {said:?}");
            last = moved;
        }
        assert!(s.free());
        assert_eq!(s.place((160, 100), Some(PHONE)), (160, 100));
        // Back near where it touched, it is not held there again.
        assert_eq!(s.place((101, 100), Some(PHONE)), (101, 100));
    }

    #[test]
    fn the_slop_follows_the_scale_the_picture_is_shown_at() {
        // 12 output pixels: 4.3 CSS pixels on the phone, a tremble.
        let mut small = Still::new((0, 0));
        assert_eq!(small.place((12, 0), Some(PHONE)), (0, 0));
        // Enlarged four times on the device, the same 12 output pixels are
        // 17 CSS pixels under the finger: a slide.
        let mut enlarged = Still::new((0, 0));
        assert_eq!(enlarged.place((12, 0), Some(PHONE * 4.0)), (12, 0));
        // Shown one to one, the slop is 8 output pixels.
        let mut whole = Still::new((0, 0));
        assert_eq!(whole.place((8, 0), Some(1.0)), (0, 0));
        assert_eq!(whole.place((12, 0), Some(1.0)), (8, 0));
        assert_eq!(whole.place((16, 0), Some(1.0)), (16, 0));
    }

    #[test]
    fn without_a_scale_a_finger_goes_where_it_is() {
        let mut s = Still::new((5, 5));
        assert_eq!(s.place((5, 5), None), (5, 5));
        assert!(!s.free());
        assert_eq!(s.place((6, 5), None), (6, 5));
        assert!(s.free());
        let mut s = Still::new((5, 5));
        assert_eq!(s.place((6, 5), Some(0.0)), (6, 5));
        let mut s = Still::new((5, 5));
        assert_eq!(s.place((6, 5), Some(f64::NAN)), (6, 5));
    }
}
