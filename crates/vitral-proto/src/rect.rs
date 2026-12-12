// SPDX-License-Identifier: AGPL-3.0-only
//! Rectangles in layer and output coordinates.

/// A rectangle in layer or output coordinates, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    /// Left edge.
    pub x: u32,
    /// Top edge.
    pub y: u32,
    /// Width.
    pub w: u32,
    /// Height.
    pub h: u32,
}

impl Rect {
    /// A rectangle of `w` by `h` pixels with its top-left corner at
    /// (`x`, `y`).
    pub const fn new(x: u32, y: u32, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }

    /// The number of pixels covered.
    #[must_use]
    pub fn area(&self) -> u64 {
        u64::from(self.w) * u64::from(self.h)
    }

    /// Returns true if the rectangle covers no pixel.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    /// Returns true if the rectangle lies entirely inside a surface of
    /// `width` by `height` pixels. Never overflows.
    #[must_use]
    pub fn fits_in(&self, width: u32, height: u32) -> bool {
        u64::from(self.x) + u64::from(self.w) <= u64::from(width)
            && u64::from(self.y) + u64::from(self.h) <= u64::from(height)
    }

    /// The smallest rectangle that contains both `self` and `other`.
    ///
    /// Edges beyond `u32::MAX` saturate. Rectangles that fit in a layer or
    /// output (at most [`crate::MAX_DIMENSION`] a side) never reach that.
    #[must_use]
    pub fn union(self, other: Rect) -> Rect {
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = self
            .x
            .saturating_add(self.w)
            .max(other.x.saturating_add(other.w));
        let y1 = self
            .y
            .saturating_add(self.h)
            .max(other.y.saturating_add(other.h));
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }
}

#[cfg(test)]
mod tests {
    use super::Rect;

    #[test]
    fn a_union_holds_both_rectangles() {
        let a = Rect::new(10, 20, 5, 5);
        let b = Rect::new(0, 22, 4, 10);
        assert_eq!(a.union(b), Rect::new(0, 20, 15, 12));
        assert_eq!(b.union(a), a.union(b));
        assert_eq!(a.union(a), a);
    }

    #[test]
    fn a_union_saturates_instead_of_overflowing() {
        let far = Rect::new(u32::MAX - 1, 0, 10, 1);
        assert_eq!(
            far.union(Rect::new(0, 0, 1, 1)),
            Rect::new(0, 0, u32::MAX, 1)
        );
    }
}
