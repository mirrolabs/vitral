// SPDX-License-Identifier: AGPL-3.0-only
//! With `--stats`, what held a frame that waited long at the sender: a line
//! in the log, at most every [`SAID_EVERY`], for a frame whose oldest change
//! waited over [`LATE`] to go. Flow control ([`crate::held`]), a whole
//! frame waiting for the one before, the bands of a large change, or the
//! encoder: a short stall during steady playback can then be told apart
//! from a link that is slow.

use std::time::{Duration, Instant};

use super::{Changed, Connected, Serving};
use crate::held::Held;

/// How long a frame's oldest change may wait before what held it is said.
const LATE: Duration = Duration::from_millis(150);
/// The least time between two lines.
const SAID_EVERY: Duration = Duration::from_secs(2);
/// How long a video picture may take to read and code before the encoder
/// counts as what held the frame: some three pictures at 60 a second.
const SLOW_VIDEO: Duration = Duration::from_millis(50);

/// What held the frames of one receiver since its last frame went.
#[derive(Default)]
pub(super) struct Late {
    /// The last reason flow control gave, and how many times it held.
    held: Option<Held>,
    times: u32,
    /// Times a whole frame waited for the one before.
    whole: u32,
    /// The longest a video picture took since the last frame.
    video: Duration,
    /// Whether the last frame left part of a large change for later.
    paced: bool,
    /// When a line was last said, and the late frames not said since.
    said: Option<Instant>,
    unsaid: u32,
}

/// True if flow control holds `c`'s next frame, which is then noted.
pub(super) fn held(c: &mut Connected, serving: Serving) -> bool {
    let output = c.receiver.output();
    let fps = serving.video.fps;
    c.receiver.set_steady_flow(serving.video.steady);
    c.receiver.set_film_flow(c.video.showing());
    let Some(held) = c.receiver.held(output, serving.max_in_flight, fps) else {
        return false;
    };
    c.late.held = Some(held);
    c.late.times += 1;
    true
}

/// True if a whole frame of `c` waits for the one before to be
/// acknowledged, which is then noted.
pub(super) fn whole_waits(c: &mut Connected) -> bool {
    let waits = c.receiver.engine.unacknowledged(c.receiver.output()) > 0;
    c.late.whole += u32::from(waits);
    waits
}

/// A frame of `c` went, its oldest change from `since`, with a video
/// picture if `video`. Says what held it if it waited long.
pub(super) fn sent(c: &mut Connected, since: Option<Instant>, video: bool, serving: Serving) {
    let now = Instant::now();
    let all_sent = c.unsent == Changed::Nothing && c.pace.idle();
    // How long the picture took to read and code: measured with `--stats`.
    let coded = video.then(|| c.receiver.stats.video.last()).flatten();
    let late = &mut c.late;
    late.video = late
        .video
        .max(coded.map_or(Duration::ZERO, |&us| Duration::from_micros(us)));
    let waited = since.map_or(Duration::ZERO, |s| now.saturating_duration_since(s));
    if serving.stats && waited > LATE {
        if late
            .said
            .is_none_or(|at| now.saturating_duration_since(at) >= SAID_EVERY)
        {
            let more = std::mem::take(&mut late.unsaid);
            say!(
                serving.program,
                "{}: a frame waited {} ms, held by {}{}",
                c.receiver.name,
                waited.as_millis(),
                late.why(),
                if more > 0 {
                    format!(
                        "; {more} more over {} ms since the last said",
                        LATE.as_millis()
                    )
                } else {
                    String::new()
                }
            );
            late.said = Some(now);
        } else {
            late.unsaid += 1;
        }
    }
    let (said, unsaid) = (late.said, late.unsaid);
    *late = Late {
        paced: !all_sent,
        said,
        unsaid,
        ..Late::default()
    };
}

impl Late {
    /// What held the frame, in words: each cause seen while it waited.
    fn why(&self) -> String {
        let mut causes = Vec::new();
        if let Some(held) = self.held {
            causes.push(format!("{held}, {} times", self.times));
        }
        if self.whole > 0 {
            causes.push(format!(
                "a whole frame waiting for the last to be acknowledged, {} times",
                self.whole
            ));
        }
        if self.video >= SLOW_VIDEO {
            causes.push(format!("the encoder, {} ms", self.video.as_millis()));
        }
        if self.paced {
            causes.push("the pace: a large change went in bands".to_owned());
        }
        if causes.is_empty() {
            "nothing at the sender: the picture came late, or other devices' frames went first"
                .to_owned()
        } else {
            causes.join("; ")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_held_a_frame_is_said_cause_by_cause() {
        let mut late = Late::default();
        assert!(late.why().starts_with("nothing at the sender"));
        late.held = Some(Held::Writer { queued: 512 * 1024 });
        late.times = 3;
        late.video = Duration::from_millis(80);
        assert_eq!(
            late.why(),
            "the link writer holds 512 KB, 3 times; the encoder, 80 ms"
        );
        late.paced = true;
        late.video = Duration::from_millis(9);
        assert!(late
            .why()
            .ends_with("; the pace: a large change went in bands"));
    }
}
