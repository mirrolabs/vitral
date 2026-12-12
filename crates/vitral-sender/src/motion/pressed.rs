// SPDX-License-Identifier: AGPL-3.0-only
//! Burst motion, continuation, input suppression, and lower-threshold motion
//! while the link cannot carry changes exactly.
//!
//! Sustained playback normally requires video-sized frames over a second. When
//! the link cannot carry changes exactly ([`Motion::press`], decided from what
//! frames cost and how long they wait), smaller moving content (a sprite, a
//! game or a scrolling page whose copies fall behind) activates the video layer
//! sooner too. Only windows moving, which layer copies send for a few bytes,
//! still hold video back while pressed.

use super::*;

/// How long pressed motion must persist before it counts as playing: shorter
/// than for a film, as the encoder is already warm.
pub(super) const CONFIRM: Duration = Duration::from_millis(120);
/// The fewest pressed-sized pictures within the window.
pub(super) const PICTURES: usize = 5;
/// Minimum changed tile columns per band, bands, and total tiles in a picture
/// for pressed motion (about 160 by 160 pixels).
pub(super) const MIN_BAND_TILES: u32 = 5;
pub(super) const MIN_BANDS: u32 = 5;
pub(super) const MIN_TILES: usize = 24;

/// How long after a picture that changed much of the screen it still counts
/// as moving ([`Motion::burst`]): a few pictures' time.
pub(super) const BURST_FOR: Duration = Duration::from_millis(100);
/// The share of the screen's tiles one picture must change to be a burst:
/// a menu opening, a page shown, not a letter typed.
const BURST_SHARE: usize = 40;
/// How long after its last picture that changed [`GOING_ON_SHARE`] of the
/// screen motion that started still goes on ([`Motion::going_on`]).
const GOING_ON_FOR: Duration = Duration::from_millis(200);
/// The share of the screen's tiles a picture must change for motion that
/// started to go on: an animation slowing to its end still does, a letter
/// typed does not.
const GOING_ON_SHARE: usize = 400;
/// How long after a click or a tap a smaller change starts video too
/// ([`Motion::clicked`]): a menu's first, faint picture.
const EXPECTED_FOR: Duration = Duration::from_millis(600);

impl Motion {
    /// True if the latest picture, within `BURST_FOR` of `now`, changed at
    /// least a fortieth of the screen's tiles, while no window moves: what
    /// moves then goes as video from its first picture, the encoder being
    /// awake, rather than once sustained playback is confirmed. On a steady
    /// screen, an eighth of them.
    pub fn burst(&mut self, now: Instant) -> bool {
        let least = self.burst_least(now);
        let big = self
            .pictures
            .back()
            .is_some_and(|p| now.saturating_duration_since(p.at) <= BURST_FOR && p.tiles >= least);
        big && !self.held_back(now, least)
    }

    /// The fewest tiles a picture changes that is a burst at `now`
    /// ([`Motion::burst`]).
    pub(super) fn burst_least(&self, now: Instant) -> usize {
        let tiles = (self.columns * self.rows) as usize;
        let share = if self.expected(now) {
            GOING_ON_SHARE
        } else {
            BURST_SHARE
        };
        if self.strict() {
            self.starts_least()
        } else {
            (tiles / share).max(1)
        }
    }

    /// True within `EXPECTED_FOR` of a click or a tap ([`Motion::clicked`]).
    pub(super) fn expected(&self, now: Instant) -> bool {
        self.expected_until.is_some_and(|until| now < until)
    }

    /// A click or a tap at `at`: for `EXPECTED_FOR`, a picture that
    /// changes as little as `GOING_ON_SHARE` of the screen starts video,
    /// so what the click opens goes as video from its first, faint picture.
    pub fn clicked(&mut self, at: Instant) {
        self.expected_until = Some(at + EXPECTED_FOR);
    }

    /// True if a picture within `GOING_ON_FOR` of `now` changed at least
    /// `GOING_ON_SHARE` of the screen's tiles, while no window moves:
    /// motion that started, a menu's whole animation down to its last, small
    /// steps, goes on as video rather than going exact halfway through.
    pub fn going_on(&mut self, now: Instant) -> bool {
        let tiles = (self.columns * self.rows) as usize;
        let least = (tiles / GOING_ON_SHARE).max(1);
        let recent = self
            .pictures
            .iter()
            .rev()
            .take_while(|p| now.saturating_duration_since(p.at) <= GOING_ON_FOR);
        let changing = recent.into_iter().any(|p| p.tiles >= least);
        changing && !self.held_back(now, least)
    }

    /// [`Motion::no_video`] for a picture that would have started or gone
    /// on as video, said in the log at most once a second.
    fn held_back(&self, now: Instant, tiles: usize) -> bool {
        static SAID: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
        if !self.no_video(now) {
            return false;
        }
        {
            let mut said = crate::lock(&SAID);
            if said.is_none_or(|at| now.saturating_duration_since(at) >= Duration::from_secs(1)) {
                *said = Some(now);
                let why = if self.windows_moving(now) {
                    "a window moves"
                } else {
                    "content scrolled"
                };
                eprintln!("motion: a change of {tiles} tiles or more goes exact: {why}");
            }
        }
        true
    }

    /// True while windows move ([`Motion::rearranged`]).
    pub fn windows_moving(&self, now: Instant) -> bool {
        self.windows_until.is_some_and(|until| now < until)
    }

    /// True while windows move or content scrolls ([`Motion::rearranged`],
    /// [`Motion::scrolled`]): exact copies are keeping video held back.
    pub fn is_rearranging(&self, now: Instant) -> bool {
        self.rearranging(now)
    }

    /// A wheel turned or a finger moved at `at`: content scrolls, by hand,
    /// so no click or tap expects what changes to be video any more.
    pub fn scrolled_by_hand(&mut self, at: Instant) {
        self.expected_until = None;
        self.scrolled(at);
    }

    /// A finger drags what is no scroll at `now`, a selection rectangle or a
    /// drawing ([`crate::screen::Latest::drag_frame`]): what changes is
    /// video again, as after a tap, for as long as each move renews it
    /// ([`Motion::clicked`]); only windows that move still hold it back.
    pub fn not_a_scroll(&mut self, now: Instant) {
        self.quiet_until = self.windows_until.filter(|&until| now < until);
        self.clicked(now);
    }

    /// Windows that move are no reason against video any more: their copies
    /// did not pay ([`crate::screen::Latest::frame_sent`]).
    pub fn copies_unpaid(&mut self) {
        self.windows_until = None;
        self.quiet_until = None;
    }

    /// Says whether the link cannot carry what changes exactly: then smaller
    /// sustained motion activates the video layer sooner too.
    pub fn press(&mut self, pressed: bool) {
        self.pressed = pressed;
    }

    /// True while windows move or content scrolls and video is held back
    /// (`no_video`).
    pub fn held_exact(&self, now: Instant) -> bool {
        self.no_video(now)
    }

    /// True if what changes now is no video: while windows move, and while
    /// content scrolls unless pressed.
    pub(super) fn no_video(&self, now: Instant) -> bool {
        // What a click or a tap opens goes as video, though it slides as a
        // scroll would: only a window dragged keeps it exact.
        if self.expected(now) {
            return self.windows_moving(now);
        }
        if self.pressed {
            self.windows_until.is_some_and(|until| now < until)
        } else {
            self.rearranging(now)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::changed;
    use super::*;

    /// Moves a `size` square from left to right along row `top`, `speed`
    /// pixels a second, for `pictures` pictures at `fps`.
    fn sweep(
        motion: &mut Motion,
        start: Instant,
        (fps, pictures): (u32, u32),
        (top, size, speed): (u32, u32, u32),
    ) -> Instant {
        let step = Duration::from_secs(1) / fps;
        let mut at = start;
        for i in 0..pictures {
            let x = (i * speed / fps) % (motion.width - size);
            motion.picture(at, &changed(motion.height, (x, top, size, size)));
            at += step;
        }
        at
    }

    #[test]
    fn content_moving_across_is_no_video_while_the_link_carries_it() {
        let mut motion = Motion::new(2340, 1080);
        let start = Instant::now();
        let at = sweep(&mut motion, start, (50, 100), (300, 160, 960));
        assert!(!motion.playing(at));
    }

    #[test]
    fn content_moving_across_goes_as_video_while_the_link_falls_behind() {
        let mut motion = Motion::new(2340, 1080);
        motion.press(true);
        let start = Instant::now();
        let at = sweep(&mut motion, start, (50, 40), (300, 160, 960));
        assert!(motion.playing(at), "moving content goes as video");
        // It stays while the content keeps moving.
        let at = sweep(&mut motion, at, (50, 100), (300, 160, 960));
        assert!(motion.playing(at), "still moving");
        // Once still, it ends: what it showed is sent exactly again.
        assert!(!motion.playing(at + Duration::from_secs(3)));
    }

    #[test]
    fn content_scrolled_goes_as_video_only_while_pressed() {
        let start = Instant::now();
        let mut calm = Motion::new(2340, 1080);
        calm.scrolled(start);
        let at = sweep(&mut calm, start, (50, 40), (300, 160, 960));
        assert!(!calm.playing(at), "scrolling stays exact");
        let mut pressed = Motion::new(2340, 1080);
        pressed.press(true);
        pressed.scrolled(start);
        let at = sweep(&mut pressed, start, (50, 40), (300, 160, 960));
        assert!(pressed.playing(at), "while the link falls behind");
        // Windows moving keep it exact even then.
        let mut moving = Motion::new(2340, 1080);
        moving.press(true);
        moving.rearranged(start);
        let at = sweep(&mut moving, start, (50, 30), (300, 160, 960));
        assert!(!moving.playing(at));
    }

    #[test]
    fn a_large_change_is_a_burst_a_small_one_or_a_window_moving_is_not() {
        let start = Instant::now();
        let mut motion = Motion::new(1920, 1080);
        motion.press(true);
        // A menu of 600 by 700 opening: a burst, for a moment.
        motion.picture(start, &changed(1080, (100, 200, 600, 700)));
        assert!(motion.burst(start));
        assert!(!motion.burst(start + Duration::from_millis(300)));
        // A word typed: no burst.
        let at = start + Duration::from_secs(1);
        motion.picture(at, &changed(1080, (100, 200, 120, 20)));
        assert!(!motion.burst(at));
        // A window dragged: its layer is copied, no burst.
        let at = at + Duration::from_secs(1);
        motion.rearranged(at);
        motion.picture(at, &changed(1080, (100, 200, 600, 700)));
        assert!(!motion.burst(at));
    }

    #[test]
    fn after_a_click_a_smaller_change_starts_video() {
        let start = Instant::now();
        let mut motion = Motion::new(1920, 1080);
        motion.press(true);
        // A small menu's first, faint picture: no burst on its own.
        motion.picture(start, &changed(1080, (100, 200, 200, 96)));
        assert!(!motion.burst(start));
        // Just after a click, it is.
        let at = start + Duration::from_secs(1);
        motion.clicked(at);
        motion.picture(at, &changed(1080, (100, 200, 200, 96)));
        assert!(motion.burst(at));
        // Long after, no longer.
        let later = at + Duration::from_secs(2);
        motion.picture(later, &changed(1080, (100, 200, 200, 96)));
        assert!(!motion.burst(later));
    }

    #[test]
    fn motion_that_started_goes_on_until_still_but_not_for_typing() {
        let start = Instant::now();
        let mut motion = Motion::new(1920, 1080);
        motion.press(true);
        motion.picture(start, &changed(1080, (100, 200, 600, 700)));
        // The animation's last, small steps: it goes on, though no burst.
        let at = start + Duration::from_millis(150);
        motion.picture(at, &changed(1080, (100, 200, 200, 64)));
        assert!(!motion.burst(at));
        assert!(motion.going_on(at));
        // Still since: over.
        assert!(!motion.going_on(at + Duration::from_millis(300)));
        // A word typed goes exact.
        let at = at + Duration::from_secs(2);
        motion.picture(at, &changed(1080, (100, 200, 60, 20)));
        assert!(!motion.going_on(at));
    }

    #[test]
    fn scattered_changes_are_no_video_even_when_pressed() {
        let mut motion = Motion::new(1920, 1080);
        motion.press(true);
        let start = Instant::now();
        // A clock and a cursor-sized animation, far apart.
        let mut at = start;
        for i in 0..40u32 {
            let rows = if i % 2 == 0 {
                changed(1080, (1800, 0, 100, 20))
            } else {
                changed(1080, (200, 900, 40, 40))
            };
            motion.picture(at, &rows);
            at += Duration::from_millis(20);
        }
        assert!(!motion.playing(at));
    }

    #[test]
    fn what_a_click_opens_is_video_though_it_slides_as_a_scroll() {
        let start = Instant::now();
        let mut motion = Motion::new(1920, 1080);
        // A menu sliding up, found as content scrolled: exact on its own.
        motion.scrolled(start);
        motion.picture(start, &changed(1080, (100, 200, 600, 700)));
        assert!(!motion.burst(start));
        // Just after a click, video.
        let at = start + Duration::from_millis(100);
        motion.clicked(at);
        motion.picture(at, &changed(1080, (100, 200, 600, 700)));
        assert!(motion.burst(at));
        assert!(motion.going_on(at));
        // A window dragged just after a click stays exact: its layer is
        // copied.
        motion.rearranged(at);
        assert!(!motion.burst(at));
    }

    #[test]
    fn a_drag_that_is_no_scroll_is_video_from_a_small_change_until_windows_move() {
        let start = Instant::now();
        let mut motion = Motion::new(1920, 1080);
        // A finger moved: held back as a scroll, even a large change.
        motion.scrolled_by_hand(start);
        motion.picture(start, &changed(1080, (100, 200, 600, 700)));
        assert!(!motion.burst(start));
        // Found no scroll: a selection's thin edge, a 400th of the screen,
        // starts video at once, as after a tap.
        let at = start + Duration::from_millis(30);
        motion.not_a_scroll(at);
        motion.picture(at, &changed(1080, (700, 200, 40, 200)));
        assert!(motion.burst(at) && motion.going_on(at));
        // Content the engine then finds scrolled does not hold it back.
        motion.scrolled(at);
        assert!(motion.burst(at));
        // A window dragged still does.
        motion.rearranged(at);
        motion.not_a_scroll(at);
        assert!(!motion.burst(at));
    }
}
