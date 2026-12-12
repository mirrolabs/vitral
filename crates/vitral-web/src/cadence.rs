// SPDX-License-Identifier: AGPL-3.0-only
//! How evenly the page shows a video drawn straight: the decoded pictures
//! it was given, those it showed, and the time between two shown.
//!
//! A picture is shown by the first present after the page was given it. A
//! picture given while the one before had not been presented takes its
//! place, and the one before is never seen. Automated tests read the
//! counts and the intervals to measure a playing video's judder.

/// The most intervals kept, the oldest forgotten: a minute at 60 a second.
const KEPT: usize = 3600;

/// The pictures of the videos drawn straight, as the page showed them.
#[derive(Debug, Default)]
pub struct Cadence {
    /// A picture was given since the last present.
    fresh: bool,
    /// When a present last showed a new picture, in milliseconds.
    last: Option<f64>,
    /// Pictures given, and pictures replaced before a present showed them.
    given: u32,
    replaced: u32,
    /// The time between two presents that showed a new picture, each in
    /// milliseconds.
    intervals: Vec<f32>,
}

impl Cadence {
    /// The page was given a decoded picture.
    pub fn picture(&mut self) {
        self.given += 1;
        if std::mem::replace(&mut self.fresh, true) {
            self.replaced += 1;
        }
    }

    /// The page presented at `now`, in milliseconds.
    pub fn presented(&mut self, now: f64) {
        if !std::mem::take(&mut self.fresh) {
            return;
        }
        if let Some(last) = self.last.replace(now) {
            if self.intervals.len() >= KEPT {
                self.intervals.remove(0);
            }
            self.intervals.push((now - last) as f32);
        }
    }

    /// The pictures given, those never shown, then each interval kept.
    pub fn report(&self) -> Vec<f64> {
        let mut report = vec![f64::from(self.given), f64::from(self.replaced)];
        report.extend(self.intervals.iter().map(|&i| f64::from(i)));
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_replaced_before_a_present_is_counted_as_never_shown() {
        let mut c = Cadence::default();
        c.picture();
        c.presented(10.0);
        // A present with no new picture measures nothing.
        c.presented(18.0);
        c.picture();
        c.picture();
        c.presented(43.5);
        c.picture();
        c.presented(60.0);
        assert_eq!(c.report(), vec![4.0, 1.0, 33.5, 16.5]);
    }

    #[test]
    fn only_the_newest_intervals_are_kept() {
        let mut c = Cadence::default();
        for i in 0..=(KEPT + 5) {
            c.picture();
            c.presented(i as f64);
        }
        assert_eq!(c.report().len(), 2 + KEPT);
    }
}
