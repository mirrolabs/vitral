// SPDX-License-Identifier: AGPL-3.0-only
//! Whether the page draws its picture at an animation frame, with WebGL.
//!
//! A present draws the whole canvas: the exact picture, each video over it
//! and the cursor. A tablet of 2560 by 1600 at 120 Hz drew all of that 120
//! times a second while a film gave it 30 to 60 pictures, on the GPU that
//! also takes each decoded picture. So a present is drawn only where
//! something changed since the last one, while a video plays.
//!
//! On a screen where no video plays, the page still draws at every
//! animation frame, changed or not: a phone left without a touch or a
//! change otherwise lets its GPU and the browser's drawing doze, and the
//! first menu opened after a while comes slower than the next.

/// How long after a video's picture the page draws only what changed, in
/// milliseconds: longer than the time between two pictures of a slow film.
pub const PLAYING_MS: f64 = 250.0;

/// How many pictures shown a note to the sender's log counts: ten seconds
/// of a film at 60 a second, as the decoder's own note does (`www/video.js`).
pub const NOTED: u32 = 600;

/// What changed since the page last drew, and when a video's picture last
/// came.
#[derive(Debug, Default)]
pub struct Presents {
    changed: bool,
    video_at: Option<f64>,
    /// Animation frames at which the page drew, and those it left as they
    /// were, for tests.
    drawn: u32,
    skipped: u32,
    /// The videos' pictures shown, and how long the page took to show
    /// them, from being given each to its present: in all, and the longest,
    /// in milliseconds.
    pictures: u32,
    took: f64,
    longest: f64,
    /// The same since the last note: animation frames drawn and left,
    /// pictures shown, and how long they took, in all and at most.
    noted: (u32, u32, u32, f64, f64),
}

impl Presents {
    /// The picture, a video, a mask or the cursor changed.
    pub fn changed(&mut self) {
        self.changed = true;
    }

    /// A video's decoded picture came at `now`, in milliseconds.
    pub fn video(&mut self, now: f64) {
        self.video_at = Some(now);
        self.changed = true;
    }

    /// Whether the page draws at the animation frame at `now`: where
    /// something changed since it last drew, or always while no video's
    /// picture came for [`PLAYING_MS`].
    pub fn due(&mut self, now: f64) -> bool {
        let playing = self.video_at.is_some_and(|at| now - at < PLAYING_MS);
        let due = std::mem::take(&mut self.changed) || !playing;
        if due {
            self.drawn += 1;
            self.noted.0 += 1;
        } else {
            self.skipped += 1;
            self.noted.1 += 1;
        }
        due
    }

    /// The page showed a video's picture `ms` milliseconds after it was
    /// given it.
    pub fn shown(&mut self, ms: f64) {
        self.pictures += 1;
        self.took += ms;
        self.longest = self.longest.max(ms);
        self.noted.2 += 1;
        self.noted.3 += ms;
        self.noted.4 = self.noted.4.max(ms);
    }

    /// Every [`NOTED`] pictures shown, a line for the sender's log: how
    /// long the page took to show a picture it was given, which with the
    /// decoder's time is what a device spends on each picture of a film.
    pub fn note(&mut self) -> Option<String> {
        let (drawn, left, pictures, took, longest) = self.noted;
        if pictures < NOTED {
            return None;
        }
        self.noted = Default::default();
        Some(format!(
            "vitral: the page showed {pictures} video pictures {:.1} ms after it was given each \
             on average, {longest:.1} ms at most; it drew at {drawn} animation frames and left \
             {left} as they were",
            took / f64::from(pictures)
        ))
    }

    /// The animation frames at which the page drew, and those it left as
    /// they were.
    pub fn counts(&self) -> (u32, u32) {
        (self.drawn, self.skipped)
    }

    /// For tests and measurements: the animation frames drawn, those left
    /// as they were, the videos' pictures shown, and how long the page took
    /// to show them, in all and at most, in milliseconds.
    pub fn report(&self) -> Vec<f64> {
        vec![
            f64::from(self.drawn),
            f64::from(self.skipped),
            f64::from(self.pictures),
            self.took,
            self.longest,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn while_a_video_plays_only_what_changed_is_drawn() {
        let mut p = Presents::default();
        // A film of 30 pictures a second on a screen of 120 Hz.
        let mut drawn = 0;
        for frame in 0..120 {
            let now = f64::from(frame) * 8.33;
            if frame % 4 == 0 {
                p.video(now);
            }
            drawn += u32::from(p.due(now));
        }
        assert_eq!(drawn, 30);
        assert_eq!(p.counts(), (30, 90));
    }

    #[test]
    fn a_change_between_two_pictures_is_drawn_at_the_next_frame() {
        let mut p = Presents::default();
        p.video(0.0);
        assert!(p.due(1.0));
        assert!(!p.due(9.0));
        // The cursor moved, or exact pixels came.
        p.changed();
        assert!(p.due(17.0));
        assert!(!p.due(25.0));
    }

    #[test]
    fn what_the_page_took_is_said_every_few_hundred_pictures() {
        let mut p = Presents::default();
        for i in 0..NOTED {
            assert!(p.note().is_none(), "picture {i}");
            p.video(f64::from(i) * 16.0);
            assert!(p.due(f64::from(i) * 16.0 + 4.0));
            assert!(!p.due(f64::from(i) * 16.0 + 12.0));
            p.shown(if i == 7 { 30.0 } else { 4.0 });
        }
        let note = p.note().expect("a note");
        assert!(note.contains("600 video pictures 4.0 ms"), "{note}");
        assert!(note.contains("30.0 ms at most"), "{note}");
        assert!(
            note.contains("drew at 600 animation frames and left 600"),
            "{note}"
        );
        // The next note counts from here.
        assert!(p.note().is_none());
        assert_eq!(p.report()[2], 600.0);
    }

    #[test]
    fn a_screen_with_no_video_is_drawn_at_every_frame() {
        let mut p = Presents::default();
        assert!(p.due(0.0));
        assert!(p.due(16.7));
        // And again once the video's last picture is old.
        p.video(20.0);
        assert!(p.due(33.0));
        assert!(!p.due(50.0));
        assert!(p.due(20.0 + PLAYING_MS));
    }
}
