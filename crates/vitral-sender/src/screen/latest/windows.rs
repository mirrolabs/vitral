// SPDX-License-Identifier: AGPL-3.0-only
//! Where the recorder says the windows are, with each picture.

use std::sync::atomic::Ordering;
use std::time::Instant;

use super::{Latest, UNPAID_FOR};
use crate::screen::moves::{Seen, WindowClass, WindowRect};

impl Latest {
    /// Closes this single screen (without stopping other screens), waking
    /// its sender loop so capture, cursor, and serve threads can exit cleanly.
    pub fn close(&self) {
        self.closed.store(true, Ordering::Release);
        self.load.set_active(false);
        self.wake();
    }

    /// True once [`Latest::close`] has been called for this screen.
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// Where the windows were seen for the last picture; empty where the
    /// recorder does not know them.
    pub fn windows(&self) -> Seen {
        self.slot
            .lock()
            .map(|slot| slot.windows.clone())
            .unwrap_or_default()
    }

    /// Says whether the windows listed in stacking order decide where the
    /// video shows and how a moved window is copied
    /// ([`crate::screen::Serving::window_aware`]).
    pub fn set_window_aware(&self, aware: bool) {
        let mut slot = crate::lock(&self.slot);
        slot.windows.aware = aware;
        if let Some(motion) = slot.motion.take() {
            slot.motion = Some(motion.confined(aware));
        }
    }

    /// True if the windows listed decide where the video shows
    /// ([`Latest::set_window_aware`]).
    pub fn window_aware(&self) -> bool {
        self.slot.lock().is_ok_and(|slot| slot.windows.aware)
    }

    /// Says where the windows are, listed just after the picture about to
    /// be recorded was taken, in no particular order.
    pub fn set_windows(&self, windows: Vec<WindowRect>) {
        self.list_windows(windows, false, Vec::new(), Instant::now());
    }

    /// Says where the windows are, as [`Latest::set_windows`], listed in
    /// stacking order, the topmost first: what the windows above a moved
    /// one cover is then left out of its copy where the whole copy fails.
    pub fn set_stacked_windows(&self, windows: Vec<WindowRect>) {
        self.list_windows(windows, true, Vec::new(), Instant::now());
    }

    /// Says where the windows are, as [`Latest::set_stacked_windows`], with
    /// their `classes`: those of the shell, the system's taskbars and
    /// desktop, never show the video, as their content is the system's,
    /// not a film; the others' classes name them in the log.
    pub fn set_stacked_windows_with_classes(
        &self,
        windows: Vec<WindowRect>,
        classes: Vec<WindowClass>,
    ) {
        self.list_windows(windows, true, classes, Instant::now());
    }

    /// [`Latest::set_stacked_windows_with_classes`], at `now`.
    #[cfg(test)]
    pub(crate) fn set_stacked_windows_at(
        &self,
        windows: Vec<WindowRect>,
        classes: Vec<WindowClass>,
        now: Instant,
    ) {
        self.list_windows(windows, true, classes, now);
    }

    fn list_windows(
        &self,
        windows: Vec<WindowRect>,
        stacked: bool,
        classes: Vec<WindowClass>,
        now: Instant,
    ) {
        let mut slot = crate::lock(&self.slot);
        let moved = windows.iter().any(|w| {
            slot.windows
                .now
                .iter()
                // A window dragged keeps its size; one maximized,
                // restored or resized is redrawn, which video carries.
                .any(|b| {
                    b.id == w.id
                        && (b.x, b.y) != (w.x, w.y)
                        && (b.width, b.height) == (w.width, w.height)
                })
        });
        // A window gone, minimized or closed, or of another size: the
        // system's animation and the window's shadow, drawn outside its
        // place, are not always among the areas it says changed, and a
        // minimized browser's shadow and scrollbar stayed on a phone as thin
        // lines, the screen still after. The recorder reads the whole
        // monitor again until it is still ([`Latest::settle`]).
        let rearranged = stacked
            && slot.windows.now.iter().any(|b| {
                windows
                    .iter()
                    .find(|w| w.id == b.id)
                    .is_none_or(|w| (w.width, w.height) != (b.width, b.height))
            });
        if rearranged {
            self.settle();
        }
        // A window that only moved leaves pieces behind as well, where the
        // system drew its shadow: read again once the list is still. And
        // for a moment after any change of the list, the recorder does not
        // trust the areas the system says changed ([`Latest::list_changed`]).
        if stacked && !slot.windows.now.is_empty() && slot.windows.now != windows {
            *crate::lock(&self.listed_anew) = Some(now);
            if !rearranged {
                self.settle_later();
            }
        }
        let unpaid = slot.unpaid.1.is_some_and(|until| now < until);
        if moved && unpaid {
            // Still moving: video goes on carrying it.
            slot.unpaid.1 = Some(now + UNPAID_FOR);
        } else if let (true, Some(motion)) = (moved, &mut slot.motion) {
            motion.rearranged(now);
        }
        slot.windows.before = std::mem::replace(&mut slot.windows.now, windows);
        slot.windows.stacked = stacked;
        slot.windows.shell = classes.iter().filter(|c| c.shell).map(|c| c.id).collect();
        slot.windows.classes = classes;
    }

    /// Releases scroll video suppression immediately when a paced full-area
    /// scroll could not be satisfied by in-layer `LayerCopy` (e.g. subpixel
    /// ClearType or translucent browser scrolling), avoiding torn horizontal
    /// lossless bands on frame 1. Never overrides active window-drag copying.
    pub fn scroll_not_copied(&self) -> bool {
        let Ok(mut guard) = self.slot.lock() else {
            return false;
        };
        let slot = &mut *guard;
        let now = Instant::now();
        let Some(motion) = slot.motion.as_mut().filter(|_| !slot.no_video) else {
            return false;
        };
        if !motion.is_rearranging(now) || motion.windows_moving(now) {
            return false;
        }
        slot.unpaid = (0, Some(now + UNPAID_FOR));
        motion.copies_unpaid();
        eprintln!("motion: content scrolls but its copies save little: it goes as video");
        true
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::settle::LIST_SETTLES;
    use super::*;

    fn window(id: u64, x: i32, width: u32) -> WindowRect {
        WindowRect {
            id,
            x,
            y: 0,
            width,
            height: 300,
        }
    }

    #[test]
    fn a_window_that_moved_asks_for_a_read_once_still_and_whole_pictures_meanwhile() {
        let (latest, now) = (Latest::default(), Instant::now());
        latest.set_stacked_windows_at(vec![window(1, 0, 400)], Vec::new(), now);
        assert!(!latest.list_changed_at(now), "the first list is no change");
        // The same list again: nothing.
        let next = now + Duration::from_millis(16);
        latest.set_stacked_windows_at(vec![window(1, 0, 400)], Vec::new(), next);
        assert_eq!((latest.settles(), latest.settles_later()), (0, 0));
        assert!(!latest.list_changed_at(next));
        // Dragged: a read once the list is still, not one at each step.
        let moved = next + Duration::from_millis(16);
        latest.set_stacked_windows_at(vec![window(1, 30, 400)], Vec::new(), moved);
        assert_eq!((latest.settles(), latest.settles_later()), (0, 1));
        assert!(latest.list_changed_at(moved + Duration::from_millis(900)));
        assert!(!latest.list_changed_at(moved + LIST_SETTLES));
        // Minimized: a read at once, and whole pictures again.
        let gone = moved + Duration::from_secs(5);
        latest.set_stacked_windows_at(Vec::new(), Vec::new(), gone);
        assert_eq!((latest.settles(), latest.settles_later()), (1, 1));
        assert!(latest.list_changed_at(gone));
    }

    #[test]
    fn a_request_wakes_the_recorder() {
        use std::sync::atomic::AtomicU32;
        let latest = Latest::default();
        let woken = std::sync::Arc::new(AtomicU32::new(0));
        let count = std::sync::Arc::clone(&woken);
        latest.on_settle(move || {
            count.fetch_add(1, Ordering::Relaxed);
        });
        latest.settle();
        latest.settle_later();
        assert_eq!(woken.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn a_window_gone_or_resized_asks_for_the_monitor_read_again() {
        let (latest, now) = (Latest::default(), Instant::now());
        latest.set_stacked_windows_at(vec![window(1, 0, 400)], Vec::new(), now);
        let asked = latest.settles();
        // Dragged, of the same size: no read.
        latest.set_stacked_windows_at(vec![window(1, 50, 400)], Vec::new(), now);
        assert_eq!(latest.settles(), asked);
        // Resized: a read.
        latest.set_stacked_windows_at(vec![window(1, 50, 300)], Vec::new(), now);
        assert_eq!(latest.settles(), asked + 1);
        // Minimized, gone from the list: a read.
        latest.set_stacked_windows_at(Vec::new(), Vec::new(), now);
        assert_eq!(latest.settles(), asked + 2);
    }
}
