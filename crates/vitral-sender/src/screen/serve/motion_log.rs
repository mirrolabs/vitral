// SPDX-License-Identifier: AGPL-3.0-only
//! With `--stats`, one line in the log for each change that lasts several
//! frames, such as a menu that opens: how long it lasted, how many of its
//! frames carried video and in how many tiles, how soon after it began the
//! first video picture went, and the longest a change waited to be sent. A
//! menu that opened slowly can then be told apart: no video at all, video
//! late, or few frames. And how many of its frames had the receiver copy
//! content that scrolled: a page scrolled that goes as video instead can
//! then be told apart from one that was copied.

use std::time::{Duration, Instant};

use super::Connected;

/// How long after its last frame a change counts as ended.
const ENDED_AFTER: Duration = Duration::from_millis(300);
/// The longest a change goes before it is said: one that never stops, as a
/// video playing, is said every so long.
const SAID_EVERY: Duration = Duration::from_secs(2);
/// The fewest frames a change must have to be said: a letter typed is not.
const LEAST_FRAMES: u32 = 3;

/// The change going on, frame by frame.
#[derive(Default)]
pub(super) struct MotionLog {
    started: Option<Instant>,
    last: Option<Instant>,
    frames: u32,
    with_video: u32,
    tiles_most: usize,
    first_video: Option<Duration>,
    longest_wait: Duration,
    bytes: u64,
    /// Frames that had the receiver copy content that scrolled.
    pub(super) scrolled: u32,
    /// The best a search found for content that could not be copied
    /// ([`vitral_engine::ScrollProbe`]).
    pub(super) probe: Option<vitral_engine::ScrollProbe>,
    /// The receiver's count of frames with content when last looked at: an
    /// empty frame that only keeps the link alive is no part of a change.
    counted: u32,
}

impl MotionLog {
    /// A frame went at `now`, `bytes` long, with the oldest change it
    /// carried from `since`; it carried a video picture shown in `tiles`
    /// tiles, or not.
    fn frame(
        &mut self,
        now: Instant,
        since: Option<Instant>,
        bytes: u64,
        video: bool,
        tiles: usize,
    ) {
        let since = since.unwrap_or(now);
        let started = *self.started.get_or_insert(since);
        self.last = Some(now);
        self.frames += 1;
        self.bytes += bytes;
        if video && tiles > 0 {
            self.with_video += 1;
            self.first_video
                .get_or_insert(now.saturating_duration_since(started));
        }
        self.tiles_most = self.tiles_most.max(tiles);
        self.longest_wait = self.longest_wait.max(now.saturating_duration_since(since));
    }

    /// The line to say for a change that ended by `now`, if one did.
    fn ended(&mut self, now: Instant) -> Option<String> {
        let last = self.last?;
        let long = last.saturating_duration_since(self.started?) >= SAID_EVERY;
        if now.saturating_duration_since(last) < ENDED_AFTER && !long {
            return None;
        }
        let counted = self.counted;
        let done = std::mem::replace(
            self,
            Self {
                counted,
                ..Self::default()
            },
        );
        if done.frames < LEAST_FRAMES {
            return None;
        }
        let lasted = last.saturating_duration_since(done.started?);
        let video = match done.first_video {
            Some(first) => format!(
                "{} with video in up to {} tiles, the first {} ms after it began",
                done.with_video,
                done.tiles_most,
                first.as_millis()
            ),
            None => "none with video".to_owned(),
        };
        let probed = done.probe.map_or(String::new(), |p| {
            format!(
                " (not copied: by {} rows, {} of {} rows the same, {} nearly)",
                p.dy, p.exact, p.rows, p.near
            )
        });
        Some(format!(
            "a change of {:.2} s: {} frames ({:.0} a second), {video}, {} copied scrolling{probed}; \
             {} KB; longest wait {} ms",
            lasted.as_secs_f64(),
            done.frames,
            f64::from(done.frames) / lasted.as_secs_f64().max(0.001),
            done.scrolled,
            done.bytes / 1024,
            done.longest_wait.as_millis()
        ))
    }
}

/// Notes a frame sent to `c`, and says a change that ended.
pub(super) fn after_frame(
    c: &mut Connected,
    since: Option<Instant>,
    sent: usize,
    video: bool,
    program: &str,
) {
    let now = Instant::now();
    let frames = c.receiver.stats.frames;
    let content = frames != c.motion_log.counted;
    c.motion_log.counted = frames;
    if content && sent > 0 && since.is_some() {
        let tiles = c.video.shown_tiles();
        c.motion_log.frame(now, since, sent as u64, video, tiles);
    }
    idle(c, program);
}

/// Says a change of `c` that ended, if one did.
pub(super) fn idle(c: &mut Connected, program: &str) {
    if let Some(line) = c.motion_log.ended(Instant::now()) {
        if c.receiver.timed {
            say!(program, "{}: {line}", c.receiver.name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_of_several_frames_is_said_once_ended() {
        let start = Instant::now();
        let ms = |n| start + Duration::from_millis(n);
        let mut log = MotionLog::default();
        // A menu: two exact frames, then video in 40 tiles.
        log.frame(ms(10), Some(start), 50_000, false, 0);
        log.frame(ms(30), Some(ms(20)), 20_000, true, 40);
        log.frame(ms(50), Some(ms(40)), 20_000, true, 60);
        log.scrolled += 1;
        assert_eq!(log.ended(ms(100)), None);
        assert_eq!(
            log.ended(ms(400)).as_deref(),
            Some(
                "a change of 0.05 s: 3 frames (60 a second), 2 with video in up to 60 tiles, \
                 the first 30 ms after it began, 1 copied scrolling; 87 KB; longest wait 10 ms"
            )
        );
        // A letter typed: not said.
        log.frame(ms(500), Some(ms(495)), 300, false, 0);
        assert_eq!(log.ended(ms(900)), None);
        // A change that never stops is said every two seconds.
        for n in 0..=100 {
            log.frame(ms(1000 + 20 * n), Some(ms(1000 + 20 * n)), 1000, true, 10);
        }
        assert!(log
            .ended(ms(3000))
            .is_some_and(|l| l.starts_with("a change of 2.00 s")));
        assert_eq!(log.ended(ms(3001)), None);
    }
}
