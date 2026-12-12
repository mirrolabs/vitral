// SPDX-License-Identifier: AGPL-3.0-only
//! Watches a running capture of a monitor until it is to be opened again,
//! or stopped: the sender closed, the system ended the capture, or the
//! monitor moved on the desktop or changed size.

use std::thread;
use std::time::Duration;

use crate::input::Area;

/// How often the capture is looked at.
const EVERY: Duration = Duration::from_millis(100);

/// Why the capture of a monitor stops being followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// The sender closed: the capture stops for good.
    Closed,
    /// The system ended the capture.
    Ended,
    /// The monitor moved on the desktop or changed size.
    Moved,
}

/// Waits until a capture of a monitor that was at `at` ends: `closed` says
/// whether the sender closed, `ended` whether the system ended the capture,
/// and `area` where the monitor is now.
pub fn watch(
    closed: impl Fn() -> bool,
    ended: impl Fn() -> bool,
    area: impl Fn() -> Area,
    at: Area,
) -> End {
    loop {
        if let Some(end) = look(closed(), ended(), area() != at) {
            return end;
        }
        thread::sleep(EVERY);
    }
}

/// What ends the capture, if anything, the sender's closing first.
fn look(closed: bool, ended: bool, moved: bool) -> Option<End> {
    if closed {
        Some(End::Closed)
    } else if ended {
        Some(End::Ended)
    } else if moved {
        Some(End::Moved)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: i32, width: u32) -> Area {
        Area {
            x,
            y: -169,
            width,
            height: 1600,
        }
    }

    #[test]
    fn a_monitor_that_moved_is_captured_again() {
        // A tablet's monitor slides left once the phone's beside it is
        // removed: the capture opened at 6180 is opened again at 3840.
        let end = watch(|| false, || false, || at(3840, 2560), at(6180, 2560));
        assert_eq!(end, End::Moved);
        // Resized in place, too.
        let end = watch(|| false, || false, || at(6180, 1600), at(6180, 2560));
        assert_eq!(end, End::Moved);
    }

    #[test]
    fn closing_comes_before_the_rest() {
        assert_eq!(look(true, true, true), Some(End::Closed));
        assert_eq!(look(false, true, true), Some(End::Ended));
        assert_eq!(look(false, false, false), None);
    }
}
