// SPDX-License-Identifier: AGPL-3.0-only
//! The steps of a monitor's scale in Windows (Settings, Display, Scale),
//! and how Windows counts them: relative to the scale it recommends for the
//! monitor, between a least and a most it gives (`crate::scale`).

/// The scales Windows offers, in percent, in its order.
pub const SCALES: [u32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];

/// The scale Windows uses, from the least and current steps it gives, both
/// relative to the one it recommends; the least is that many steps below
/// it, down to 100 %.
pub fn current(least: i32, now: i32) -> Option<u32> {
    let index = least.checked_neg()?.checked_add(now)?;
    SCALES.get(usize::try_from(index).ok()?).copied()
}

/// The step, relative to the one Windows recommends, for `percent`, if
/// Windows allows it between `least` and `most`.
pub fn relative(percent: u32, least: i32, most: i32) -> Option<i32> {
    let index = i32::try_from(SCALES.iter().position(|&s| s == percent)?).ok()?;
    let step = index.checked_add(least)?;
    (least..=most).contains(&step).then_some(step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_count_from_the_scale_windows_recommends() {
        // Windows recommends 150 % (two steps above 100 %), and allows up to
        // three steps above that.
        assert_eq!(current(-2, 0), Some(150));
        assert_eq!(current(-2, 1), Some(175));
        assert_eq!(current(-2, -2), Some(100));
        assert_eq!(relative(175, -2, 3), Some(1));
        assert_eq!(relative(100, -2, 3), Some(-2));
        // Beyond the most Windows allows.
        assert_eq!(relative(250, -2, 3), None);
        // Not a scale Windows offers.
        assert_eq!(relative(110, -2, 3), None);
        assert_eq!(current(-2, 20), None);
    }
}
