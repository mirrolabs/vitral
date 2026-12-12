// SPDX-License-Identifier: AGPL-3.0-only
//! Pictures read at a steady pace.

use std::thread;
use std::time::{Duration, Instant};

use vitral_sender::screen::Latest;

use super::{find, record, window_list, Shown, RETRY};

/// How long the pace of reading is watched before it is reported.
const WATCH: Duration = Duration::from_secs(5);

/// Reads the screen at a steady pace; the sender sends what changed, and
/// nothing while the screen stays still. A picture read on demand works on
/// every computer, where the system's change notifications may not deliver.
pub(super) fn follow(shown: &Shown, latest: &Latest, fps: u32) {
    let every = Duration::from_secs(1) / fps.max(1);
    let mut monitor = find(shown);
    let mut pace = Pace::default();
    loop {
        if latest.is_closed() {
            break;
        }
        let began = Instant::now();
        let picture = monitor.as_ref().map(|m| m.capture_image());
        match picture {
            Some(Ok(picture)) => {
                window_list::tell(latest, shown);
                record(latest, &picture);
            }
            // The monitor may be back under another handle, after a change
            // of display mode or the secure desktop.
            _ => {
                thread::sleep(RETRY);
                monitor = find(shown);
                continue;
            }
        }
        pace.read(began.elapsed(), fps);
        thread::sleep(every.saturating_sub(began.elapsed()));
    }
}

/// How fast the screen is read, reported once if slower than asked: the
/// system's capture takes longer on some computers than a picture lasts.
#[derive(Default)]
struct Pace {
    since: Option<Instant>,
    reads: u32,
    told: bool,
}

impl Pace {
    fn read(&mut self, took: Duration, fps: u32) {
        let since = *self.since.get_or_insert_with(Instant::now);
        self.reads += 1;
        let watched = since.elapsed();
        if watched < WATCH {
            return;
        }
        let rate = f64::from(self.reads) / watched.as_secs_f64();
        if !self.told && rate < f64::from(fps) * 0.9 {
            say!(
                "the screen is read {rate:.0} times a second, not {fps}: \
                 one read takes {} ms here",
                took.as_millis()
            );
            self.told = true;
        }
        (self.since, self.reads) = (Some(Instant::now()), 0);
    }
}
