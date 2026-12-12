// SPDX-License-Identifier: AGPL-3.0-only
//! The size the page lays the picture out in, in CSS pixels: it follows the
//! device's screen, not every change of what the browser leaves visible.
//!
//! On a tablet the browser's bars and the system's status and navigation
//! bars come and go: a finger that drags from an edge, a system gesture, the
//! installed page left and reopened. Each took 27 to 75 CSS pixels of the
//! window's height for a moment, and the page, which followed the window,
//! shrank the picture to fit (to 89 % of its pixels), resampled it, and put
//! black bands beside it, then grew it back 30 ms to a second later. Now
//! what covers the page for a while covers the picture, which stays pixel
//! for pixel; the layout changes only for a real change of the screen:
//!
//! - the screen turned, or its size or pixel ratio changed: the window's
//!   size is taken once it settles ([`SETTLE_MS`]);
//! - the window grew: taken once it settles;
//! - the window shrank by more than a bar could take ([`LARGE`]), as when
//!   the browser shares the screen with another program: taken once it
//!   stayed so for [`SUSTAINED_MS`];
//! - smaller changes, of bars, are ignored while brief so transient gestures
//!   never resample the picture, and adopted after [`BAR_SUSTAINED_MS`] if a
//!   system status bar stays visible (e.g. after pulling down the notification
//!   shade) so the bottom of the screen is never permanently cropped.
//!
//! A computer without a touch screen has no bars that come and go: there
//! the layout follows the window once it settles, as it is resized.

// Used by the page, which only a browser builds.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

/// How long the window must keep a new size before it is taken, in ms: a
/// bar that shows and hides within it changes nothing.
pub const SETTLE_MS: f64 = 250.0;
/// How long a large shrink must last before it is taken, in ms.
pub const SUSTAINED_MS: f64 = 1000.0;
/// How long a smaller shrink (a browser or system status bar staying visible
/// after exiting fullscreen, e.g. after pulling down the notification shade)
/// must persist before the layout adapts so the bottom of the screen and the
/// taskbar are not permanently cropped off-screen. Long enough (10 s) that
/// transient gesture bars and notification glances never shrink or resample
/// the picture, while a permanently stuck bar still adapts.
pub const BAR_SUSTAINED_MS: f64 = 10_000.0;
/// The share of a side past which a shrink is a new window, not a bar: the
/// browser's and the system's bars together took 18 % of a phone's height
/// held upright; a screen shared with another program halves it.
pub const LARGE: f64 = 0.3;

/// The screen the page is on: its size in CSS pixels and its pixel ratio,
/// which change when it turns or is replaced, and whether it is touched.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub width: f64,
    pub height: f64,
    pub ratio: f64,
    pub touch: bool,
}

/// The layout's size, and the change that waits to be taken.
#[derive(Debug, Default)]
pub struct Fit {
    /// The size laid out, and the screen it was laid out for.
    size: Option<(f64, f64)>,
    screen: Option<Screen>,
    /// The size that would be taken, and since when it is so.
    pending: Option<((f64, f64), f64)>,
    /// Largest viewport size observed while fullscreen on the current screen,
    /// used to detect when a system status bar stays stuck after pulling down
    /// the notification shade while the browser still reports fullscreen.
    fullscreen_max: Option<(Screen, (f64, f64))>,
    /// Stuck fullscreen viewport size for which a fullscreen re-sync was
    /// already attempted, cleared on window blur, recovery, or screen change.
    resync_tried: Option<(Screen, (f64, f64))>,
}

/// What [`Fit::seen`] decided.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Decision {
    /// The layout stays as it is.
    Keep,
    /// The layout takes this size now.
    Take(f64, f64),
    /// A change waits: ask again at this time, in ms.
    Later(f64),
}

impl Fit {
    /// The size laid out, once there is one.
    pub fn size(&self) -> Option<(f64, f64)> {
        self.size
    }

    /// The window is `seen` (its inner width and height, in CSS pixels) at
    /// `now` (ms), on `screen`: what the layout does.
    pub fn seen(&mut self, now: f64, screen: Screen, seen: (f64, f64)) -> Decision {
        if !(seen.0 >= 1.0 && seen.1 >= 1.0) {
            return Decision::Keep;
        }
        let Some(size) = self.size else {
            return self.take(screen, seen);
        };
        let (target, wait) = if self.screen != Some(screen) || !screen.touch {
            (seen, SETTLE_MS)
        } else {
            let large = |old: f64, new: f64| new < old * (1.0 - LARGE);
            let is_large = large(size.0, seen.0) || large(size.1, seen.1);
            let shrank = seen.0 < size.0 || seen.1 < size.1;
            let wait = if is_large {
                SUSTAINED_MS
            } else if shrank {
                BAR_SUSTAINED_MS
            } else {
                SETTLE_MS
            };
            (seen, wait)
        };
        if target == size && self.screen == Some(screen) {
            self.pending = None;
            return Decision::Keep;
        }
        let since = match self.pending {
            Some((t, since)) if t == target => since,
            _ => now,
        };
        self.pending = Some((target, since));
        if now - since >= wait {
            return self.take(screen, target);
        }
        Decision::Later(since + wait)
    }

    fn take(&mut self, screen: Screen, size: (f64, f64)) -> Decision {
        self.size = Some(size);
        self.screen = Some(screen);
        self.pending = None;
        Decision::Take(size.0, size.1)
    }

    /// Records whether fullscreen is active at `seen` on `screen`, tracking the
    /// largest fullscreen viewport achieved on this screen so a stuck status
    /// bar can be distinguished from a permanent display cutout.
    pub fn note_fullscreen(&mut self, screen: Screen, seen: (f64, f64), active: bool) {
        if !active {
            self.resync_tried = None;
            return;
        }
        if !screen.touch || !(seen.0 >= 1.0 && seen.1 >= 1.0) {
            return;
        }
        match self.fullscreen_max {
            Some((s, max)) if s == screen => {
                let updated = (max.0.max(seen.0), max.1.max(seen.1));
                self.fullscreen_max = Some((screen, updated));
                if seen.0 >= updated.0 - 1.0 && seen.1 >= updated.1 - 1.0 {
                    self.resync_tried = None;
                }
            }
            _ => {
                self.fullscreen_max = Some((screen, seen));
                self.resync_tried = None;
            }
        }
    }

    /// Clears any one-shot fullscreen re-sync guard when the window loses
    /// focus (such as when opening the notification shade), allowing the next
    /// tap after returning to re-hide a stuck system bar.
    pub fn note_window_blur(&mut self) {
        self.resync_tried = None;
    }

    /// Returns true once when fullscreen is still reported active on `screen`
    /// but `seen` shrank by a bar-sized amount compared to the fullscreen size
    /// previously achieved on this exact screen (not a split-screen resize and
    /// not a permanent cutout).
    pub fn should_resync_fullscreen(&mut self, screen: Screen, seen: (f64, f64)) -> bool {
        if !screen.touch || !(seen.0 >= 1.0 && seen.1 >= 1.0) {
            return false;
        }
        let Some((s, full)) = self.fullscreen_max else {
            return false;
        };
        if s != screen {
            return false;
        }
        let shrank = seen.0 < full.0 - 1.0 || seen.1 < full.1 - 1.0;
        let is_large = seen.0 < full.0 * (1.0 - LARGE) || seen.1 < full.1 * (1.0 - LARGE);
        if !shrank || is_large || self.resync_tried == Some((screen, seen)) {
            return false;
        }
        self.resync_tried = Some((screen, seen));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLET: Screen = Screen {
        width: 1138.0,
        height: 711.0,
        ratio: 2.25,
        touch: true,
    };

    fn laid_out() -> Fit {
        let mut fit = Fit::default();
        assert_eq!(
            fit.seen(0.0, TABLET, (1138.0, 711.0)),
            Decision::Take(1138.0, 711.0)
        );
        fit
    }

    #[test]
    fn bars_that_come_and_go_change_nothing() {
        let mut fit = laid_out();
        // As measured on a tablet: 75, then 27 pixels taken, for 30 ms.
        assert_eq!(
            fit.seen(1000.0, TABLET, (1138.0, 636.0)),
            Decision::Later(1000.0 + BAR_SUSTAINED_MS)
        );
        assert_eq!(
            fit.seen(1010.0, TABLET, (1138.0, 684.0)),
            Decision::Later(1010.0 + BAR_SUSTAINED_MS)
        );
        assert_eq!(fit.seen(1030.0, TABLET, (1138.0, 711.0)), Decision::Keep);
        // A bar visible for 1.5 s still does not resample the picture.
        assert_eq!(
            fit.seen(2000.0, TABLET, (1138.0, 651.0)),
            Decision::Later(2000.0 + BAR_SUSTAINED_MS)
        );
        assert_eq!(
            fit.seen(3500.0, TABLET, (1138.0, 651.0)),
            Decision::Later(2000.0 + BAR_SUSTAINED_MS)
        );
        assert_eq!(fit.size(), Some((1138.0, 711.0)));
        assert_eq!(fit.seen(3600.0, TABLET, (1138.0, 711.0)), Decision::Keep);
        assert_eq!(fit.size(), Some((1138.0, 711.0)));
    }

    #[test]
    fn a_persistent_status_bar_is_adopted_and_fullscreen_restores_full_size() {
        let mut fit = laid_out();
        // After pulling down notifications and leaving fullscreen, the status
        // bar stays (~28 px shorter): ignored briefly, then adopted so the
        // bottom taskbar is not permanently cropped off-screen.
        assert_eq!(
            fit.seen(1000.0, TABLET, (1138.0, 683.0)),
            Decision::Later(1000.0 + BAR_SUSTAINED_MS)
        );
        assert_eq!(fit.size(), Some((1138.0, 711.0)));
        assert_eq!(
            fit.seen(1000.0 + BAR_SUSTAINED_MS, TABLET, (1138.0, 683.0)),
            Decision::Take(1138.0, 683.0)
        );
        assert_eq!(fit.size(), Some((1138.0, 683.0)));
        // Tapping returns to fullscreen: grows back pixel-for-pixel quickly.
        let restored = 2000.0 + BAR_SUSTAINED_MS;
        assert_eq!(
            fit.seen(restored, TABLET, (1138.0, 711.0)),
            Decision::Later(restored + SETTLE_MS)
        );
        assert_eq!(
            fit.seen(restored + SETTLE_MS, TABLET, (1138.0, 711.0)),
            Decision::Take(1138.0, 711.0)
        );
    }

    #[test]
    fn a_window_that_grows_is_taken_once_it_settles() {
        let mut fit = Fit::default();
        // A tab with the browser's bar, then full screen after a tap.
        fit.seen(0.0, TABLET, (1138.0, 655.0));
        assert_eq!(
            fit.seen(500.0, TABLET, (1138.0, 711.0)),
            Decision::Later(500.0 + SETTLE_MS)
        );
        // Shown for a moment only: back as it was, nothing waits.
        assert_eq!(fit.seen(520.0, TABLET, (1138.0, 655.0)), Decision::Keep);
        fit.seen(600.0, TABLET, (1138.0, 711.0));
        assert_eq!(
            fit.seen(600.0 + SETTLE_MS, TABLET, (1138.0, 711.0)),
            Decision::Take(1138.0, 711.0)
        );
    }

    #[test]
    fn a_large_shrink_that_lasts_is_a_new_window() {
        let mut fit = laid_out();
        // The screen shared with another program: half its height.
        assert_eq!(
            fit.seen(1000.0, TABLET, (1138.0, 350.0)),
            Decision::Later(1000.0 + SUSTAINED_MS)
        );
        assert_eq!(
            fit.seen(1500.0, TABLET, (1138.0, 350.0)),
            Decision::Later(2000.0)
        );
        assert_eq!(
            fit.seen(2000.0, TABLET, (1138.0, 350.0)),
            Decision::Take(1138.0, 350.0)
        );
        // A large shrink that went back within the time is no change.
        let mut fit = laid_out();
        fit.seen(1000.0, TABLET, (1138.0, 350.0));
        assert_eq!(fit.seen(1400.0, TABLET, (1138.0, 711.0)), Decision::Keep);
        assert_eq!(fit.seen(3000.0, TABLET, (1138.0, 711.0)), Decision::Keep);
    }

    #[test]
    fn a_turned_screen_is_taken_once_it_settles() {
        let mut fit = laid_out();
        let upright = Screen {
            width: 711.0,
            height: 1138.0,
            ..TABLET
        };
        assert_eq!(
            fit.seen(1000.0, upright, (711.0, 1138.0)),
            Decision::Later(1000.0 + SETTLE_MS)
        );
        assert_eq!(
            fit.seen(1000.0 + SETTLE_MS, upright, (711.0, 1138.0)),
            Decision::Take(711.0, 1138.0)
        );
        // Turned back, with a bar showing: the window as it is.
        fit.seen(5000.0, TABLET, (1138.0, 655.0));
        assert_eq!(
            fit.seen(5000.0 + SETTLE_MS, TABLET, (1138.0, 655.0)),
            Decision::Take(1138.0, 655.0)
        );
    }

    #[test]
    fn without_a_touch_screen_the_window_is_followed() {
        let desktop = Screen {
            width: 1920.0,
            height: 1080.0,
            ratio: 1.0,
            touch: false,
        };
        let mut fit = Fit::default();
        fit.seen(0.0, desktop, (1600.0, 900.0));
        fit.seen(100.0, desktop, (1550.0, 880.0));
        assert_eq!(
            fit.seen(100.0 + SETTLE_MS, desktop, (1550.0, 880.0)),
            Decision::Take(1550.0, 880.0)
        );
        // Nothing seen yet, or a window of no size: kept.
        assert_eq!(fit.seen(1000.0, desktop, (0.0, 880.0)), Decision::Keep);
        assert_eq!(fit.seen(1000.0, desktop, (f64::NAN, 880.0)), Decision::Keep);
    }

    #[test]
    fn stuck_fullscreen_status_bar_triggers_one_resync_per_episode() {
        let mut fit = laid_out();
        // Normal fullscreen on tablet: full 1138x711.
        fit.note_fullscreen(TABLET, (1138.0, 711.0), true);
        assert!(!fit.should_resync_fullscreen(TABLET, (1138.0, 711.0)));

        // Notification shade left a 28 px status bar stuck while fullscreen
        // remained active: first tap triggers a re-sync, repeat tap does not.
        fit.note_fullscreen(TABLET, (1138.0, 683.0), true);
        assert!(fit.should_resync_fullscreen(TABLET, (1138.0, 683.0)));
        assert!(!fit.should_resync_fullscreen(TABLET, (1138.0, 683.0)));

        // Split-screen shrink (>= 30 %) is not treated as a stuck bar.
        fit.note_window_blur();
        assert!(!fit.should_resync_fullscreen(TABLET, (1138.0, 350.0)));

        // Pulling notifications again (blur) allows one fresh re-sync attempt.
        assert!(fit.should_resync_fullscreen(TABLET, (1138.0, 683.0)));

        // Fullscreen recovers to 1138x711: clears guard and no longer resyncs.
        fit.note_fullscreen(TABLET, (1138.0, 711.0), true);
        assert!(!fit.should_resync_fullscreen(TABLET, (1138.0, 711.0)));
    }

    #[test]
    fn permanent_display_cutout_in_fullscreen_never_triggers_resync() {
        let notched = Screen {
            width: 915.0,
            height: 412.0,
            ratio: 2.625,
            touch: true,
        };
        let mut fit = Fit::default();
        fit.seen(0.0, notched, (880.0, 412.0));
        fit.note_fullscreen(notched, (880.0, 412.0), true);
        assert!(!fit.should_resync_fullscreen(notched, (880.0, 412.0)));
    }
}
