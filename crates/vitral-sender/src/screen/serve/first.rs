// SPDX-License-Identifier: AGPL-3.0-only
//! A receiver's first picture, said in the log with how long after its
//! greeting it went, and a screen that has no picture to send it yet: a
//! device whose screen shows late then says whether the sender waited.

use std::time::{Duration, Instant};

use super::Connected;

/// How long a receiver may wait for a picture before the log says that the
/// screen has recorded none yet.
const SAID_AFTER: Duration = Duration::from_secs(1);
/// How long after a receiver's first picture its pictures go whole, not
/// paced in bands, until its first input: a display made for a device is
/// blank when it starts, and its windows come back to it a second or two
/// later, the whole screen at once. Paced, that came down the phone in 54
/// bands over 1.9 s, the taskbar last. Once the device's hand acts, what
/// changes is its doing and goes paced: a window maximized just after a
/// phone connected again went whole, 3 to 7 MB a picture, and the screen
/// stood still for 3 s. So does what changes once the video shows: a
/// film's pictures, whole, went at 50 to 90 Mbit/s after each reconnect.
const WHOLE_FOR: Duration = Duration::from_secs(3);

/// What the log said of a receiver's first picture, and whether any non-black
/// pixels have been sent yet.
#[derive(Default)]
pub(super) struct First {
    sent: bool,
    /// When the first picture went.
    at: Option<Instant>,
    said_waiting: bool,
    pub(super) pixels_sent: bool,
    /// The receiver sent input: its pictures go paced from then on.
    pub(super) acted: bool,
}

/// Output size given to [`super::pace::Pace`]: `None` until the first non-black
/// picture is sent, and for [`WHOLE_FOR`] after the first picture, until
/// the receiver's first input or the video shows, so that neither a blank initial monitor frame
/// nor the windows coming back to a display just made has the first real
/// desktop paint (wallpaper, windows, taskbar) chopped into paced bands.
pub(super) fn pace_size(c: &Connected) -> Option<(u32, u32)> {
    let plays = c.video.shown_tiles() > 0;
    let settled = c.first.acted || plays || c.first.at.is_some_and(|at| at.elapsed() >= WHOLE_FOR);
    c.size.filter(|_| c.first.pixels_sent && settled)
}

/// A frame of `bytes` went to the receiver: the first is said.
pub(super) fn sent(c: &mut Connected, bytes: usize) {
    if c.first.sent {
        return;
    }
    c.first.sent = true;
    c.first.at = Some(Instant::now());
    eprintln!(
        "link: {}: first picture sent {} ms after its greeting ({} KB)",
        c.receiver.name,
        c.receiver.since_greeted().as_millis(),
        bytes.div_ceil(1024)
    );
}

/// The screen has no picture to send the receiver yet: said once, past
/// [`SAID_AFTER`].
pub(super) fn none_yet(c: &mut Connected) {
    let waited = c.receiver.since_greeted();
    if c.first.sent || c.first.said_waiting || waited < SAID_AFTER {
        return;
    }
    c.first.said_waiting = true;
    eprintln!(
        "link: {}: {} ms after its greeting, the screen has recorded no picture to send yet",
        c.receiver.name,
        waited.as_millis()
    );
}
