// SPDX-License-Identifier: AGPL-3.0-only
//! Whether a device shows exactly what this screen shows: what it says it
//! shows ([`crate::Check`]) is compared with this screen, once the device
//! had every frame sent and they hold the whole screen exactly (no video
//! shown, no tile faded roughly, nothing left to send, no picture since the
//! last one read). The log says the first answer and every change; a
//! device found to differ is sent the whole screen again.

use vitral_proto::picture_hash;

use super::{Changed, Connected, Latest};

/// What the checks of one device found.
#[derive(Default)]
pub(super) struct Exactness {
    /// The screen's count of pictures when it was last read for the device.
    read: u64,
    /// Whether the last check found the same picture, and how many did.
    same: Option<bool>,
    checks: u64,
    /// The screen read whole, kept between checks.
    scratch: Vec<u32>,
}

impl Exactness {
    /// The screen is about to be read for the device: as it is now.
    pub(super) fn reading(&mut self, latest: &Latest) {
        self.read = latest.pictures();
    }
}

/// What the device said it shows, compared with this screen when it holds
/// it whole; the log says what was found.
pub(super) fn compare(c: &mut Connected, latest: &Latest, program: &str) {
    let Some((check, had_all)) = c.receiver.take_check() else {
        return;
    };
    let settled = had_all
        && check.output == c.receiver.output()
        && c.unsent == Changed::Nothing
        && c.pace.idle()
        && !c.video.shown()
        && !c.receiver.engine.is_rough()
        && latest.pictures() == c.exactness.read;
    if !settled {
        return;
    }
    let e = &mut c.exactness;
    let Some((width, height, _)) = latest.read(None, &mut e.scratch) else {
        return;
    };
    // A picture recorded while reading, or a size the device was not sent:
    // nothing to compare.
    if latest.pictures() != e.read || c.size != Some((width, height)) {
        return;
    }
    let same = picture_hash(e.scratch.iter().copied()) == check.hash;
    e.checks += 1;
    if e.same != Some(same) {
        let name = &c.receiver.name;
        if same {
            say!(
                program, "{name}: exact: the device shows all {} pixels as this screen does ({width}x{height}, check {})",
                u64::from(width) * u64::from(height),
                e.checks
            );
        } else {
            say!(
                program, "{name}: not exact: the device's picture differs from this screen (check {}); the whole screen goes again",
                e.checks
            );
        }
    }
    if !same && e.same != Some(false) {
        c.unsent = Changed::Everything;
        // A difference from pixels the device does not show keeps them
        // wrong: plain pixels from now on.
        if c.receiver.engine.stop_deltas() {
            say!(
                program,
                "{}: deltas stop: plain pixels go from now on",
                c.receiver.name
            );
        }
    }
    e.same = Some(same);
}
