// SPDX-License-Identifier: AGPL-3.0-only
//! What a receiver's hand does to what changes: a click or a tap expects
//! what it opens to move, as video; a wheel turned or a finger that moves
//! scrolls, which stays exact, copied as it goes, unless its copies do not
//! pay. A finger that drags what does not scroll, a selection rectangle
//! drawn on the desktop, a window's edge or a drawing, is told apart by its
//! first frames: what it changes then goes as video until it lifts.

use std::time::Instant;

use super::{Latest, SCROLL_FROM, UNPAID_BYTES, UNPAID_FOR, UNPAID_FRAMES};

/// What a finger that moves does, as the frames it changes show.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(super) enum Drag {
    /// No finger moves: none touches, or one has not yet moved
    /// [`SCROLL_FROM`] from where it touched.
    #[default]
    Still,
    /// A finger moves: what changes is held back from video, as a scroll
    /// is, until a frame shows what it is. `frames` that changed enough
    /// without a copy were seen; `diagonal` if the finger set off as much
    /// across as down, as no scroll does.
    Undecided { frames: u32, diagonal: bool },
    /// Its frames were copied, as a scroll or a window moved: held back
    /// from video as before, until the copies stop paying.
    Scroll,
    /// What it changes is no scroll: it goes as video until it lifts.
    Drawn,
}

/// Frames in a row that change at least a [`DRAWN_SHARE`]th of the screen,
/// none copied as a scroll, for a finger's drag to be no scroll: two, so
/// that what the touch itself lit and leaves (a list's row, pressed) is not
/// taken for the drag; one where the finger set off diagonally.
const DRAWN_FRAMES: u32 = 2;
/// The share of the screen a frame must change to tell a drag apart: a
/// caret or a clock does not.
const DRAWN_SHARE: u64 = 400;

impl Latest {
    /// Says that a frame of `bytes` was sent, and whether part of what
    /// changed was `left` for the next frames, paced in bands. Windows that
    /// move and content that scrolls are kept exact so that the receiver
    /// copies them for a few bytes; when frames stay heavy while they do
    /// (`UNPAID_BYTES`), or what changed does not fit in a frame and goes
    /// down the screen in bands, the copies did not pay, and what moves goes
    /// as video until movement or scrolling stops. Pacing keeps each frame
    /// within the link's share, so a heavy change is seen by what it leaves,
    /// not by what a frame weighs.
    pub fn frame_sent(&self, bytes: u64, left: bool) {
        self.frame_sent_at(bytes, left, Instant::now());
    }

    pub(crate) fn frame_sent_at(&self, bytes: u64, left: bool, now: Instant) {
        let Ok(mut guard) = self.slot.lock() else {
            return;
        };
        let slot = &mut *guard;
        if slot.no_video {
            return;
        }
        let Some(motion) = slot.motion.as_mut().filter(|m| m.is_rearranging(now)) else {
            return;
        };
        if bytes <= UNPAID_BYTES && !left {
            slot.unpaid.0 = 0;
            return;
        }
        slot.unpaid.0 += 1;
        if slot.unpaid.0 >= UNPAID_FRAMES {
            let windows = motion.windows_moving(now);
            slot.unpaid = (0, Some(now + UNPAID_FOR));
            motion.copies_unpaid();
            if windows {
                eprintln!("motion: a window moves but its copies save little: it goes as video");
            } else {
                eprintln!("motion: content scrolls but its copies save little: it goes as video");
            }
        }
    }

    /// Says what a frame sent while a finger moves shows of its drag: if
    /// anything in it was `copied` (rows that scrolled, a window that
    /// moved), the drag is a scroll and stays exact, as before; if it
    /// changed at least a `DRAWN_SHARE`th of the screen, `pixels`, with
    /// no copy, for `DRAWN_FRAMES` frames, it is no scroll: a selection
    /// rectangle drawn, a window's edge dragged, a drawing. What it changes
    /// then goes as video at once, until the finger lifts, rather than
    /// exactly until frames grow heavy, which took a quarter to half a
    /// second of heavy frames. Frames that change less tell nothing.
    pub fn drag_frame(&self, copied: bool, pixels: u64) {
        self.drag_frame_at(copied, pixels, Instant::now());
    }

    pub(crate) fn drag_frame_at(&self, copied: bool, pixels: u64, now: Instant) {
        let Ok(mut guard) = self.slot.lock() else {
            return;
        };
        let slot = &mut *guard;
        let Drag::Undecided { frames, diagonal } = slot.drag else {
            return;
        };
        if slot.no_video {
            // No video to carry it: the drag stays exact, as a scroll.
            slot.drag = Drag::Scroll;
            return;
        }
        if copied {
            slot.drag = Drag::Scroll;
            return;
        }
        let screen = u64::from(slot.width) * u64::from(slot.height);
        if pixels.saturating_mul(DRAWN_SHARE) < screen.max(1) {
            return;
        }
        let frames = frames + 1;
        if frames < DRAWN_FRAMES && !diagonal {
            slot.drag = Drag::Undecided { frames, diagonal };
            return;
        }
        let Some(motion) = slot.motion.as_mut() else {
            return;
        };
        // A window dragged by the finger is copied, or found unpaid, as
        // any other window: not this.
        if motion.windows_moving(now) {
            slot.drag = Drag::Scroll;
            return;
        }
        slot.drag = Drag::Drawn;
        motion.not_a_scroll(now);
        eprintln!("motion: a finger drags what does not scroll: it goes as video until it lifts");
    }

    /// True while a finger drags what does not scroll ([`Latest::drag_frame`]):
    /// the video layer then shows even thin or small changes, and what the
    /// drag left still goes back to exact only once the finger lifts or
    /// all of it stands still ([`crate::video`]).
    pub fn dragging(&self) -> bool {
        self.slot.lock().is_ok_and(|slot| slot.drag == Drag::Drawn)
    }

    /// Says that content scrolled: what changes for a moment is no video,
    /// unless scrolling copies were already found unpaid.
    pub fn scrolled(&self) {
        self.scrolled_at(Instant::now());
    }

    pub(crate) fn scrolled_at(&self, now: Instant) {
        let mut slot = crate::lock(&self.slot);
        if slot.unpaid.1.is_some_and(|until| now < until) {
            return;
        }
        if let Some(motion) = &mut slot.motion {
            motion.scrolled(now);
        }
    }

    /// Says that the receiver clicked or tapped: what changes next is
    /// expected to move ([`crate::motion::Motion::clicked`]).
    pub fn clicked(&self) {
        let mut slot = crate::lock(&self.slot);
        if let Some(motion) = &mut slot.motion {
            motion.clicked(Instant::now());
        }
    }

    /// Says what a receiver's input does to what changes: a click or a
    /// finger touching expects what it opens to move, as video; a wheel
    /// turned, or a finger moving, scrolls, which stays exact, copied as it
    /// goes. A finger that moved `SCROLL_FROM` pixels from where it
    /// touched scrolls, though it touched a moment before: what it scrolled
    /// went as video, an e-mail's text blurred as it moved. A finger's
    /// smaller jitter, as it taps, does not. A finger whose drag is no
    /// scroll ([`Latest::drag_frame`]) keeps what it changes video until it
    /// lifts.
    pub fn input(&self, msg: &vitral_proto::Message) {
        self.input_at(msg, Instant::now());
    }

    pub(crate) fn input_at(&self, msg: &vitral_proto::Message, now: Instant) {
        use vitral_proto::{touch, Message};
        let Ok(mut guard) = self.slot.lock() else {
            return;
        };
        let slot = &mut *guard;
        let by_hand = match *msg {
            Message::PointerAxis { .. } | Message::FingerScroll { .. } => Some(true),
            Message::PointerButton { pressed: true, .. } => Some(false),
            Message::Touch { phase, x, y, .. } if phase == touch::DOWN => {
                slot.touched_at = Some((x, y));
                slot.drag = Drag::Still;
                Some(false)
            }
            Message::Touch { phase, x, y, .. } if phase == touch::MOVE => {
                let (dx, dy) = slot
                    .touched_at
                    .map_or((0, 0), |(x0, y0)| (x.abs_diff(x0), y.abs_diff(y0)));
                let far = dx.max(dy) >= SCROLL_FROM;
                if far {
                    slot.touched_at = None;
                }
                // A move that is not yet a scroll keeps the tap's video.
                let moves = far || slot.touched_at.is_none();
                if moves && slot.drag == Drag::Still {
                    let diagonal = far && dx.min(dy) * 2 >= dx.max(dy);
                    slot.drag = Drag::Undecided {
                        frames: 0,
                        diagonal,
                    };
                }
                moves.then_some(true)
            }
            Message::Touch { phase, .. } if phase == touch::UP || phase == touch::CANCEL => {
                slot.drag = Drag::Still;
                None
            }
            _ => None,
        };
        let drawn = slot.drag == Drag::Drawn;
        let Some(motion) = slot.motion.as_mut() else {
            return;
        };
        let unpaid = slot.unpaid.1.is_some_and(|until| now < until);
        match by_hand {
            // Still drawing: what it changes stays video, as a tap's.
            Some(true) if drawn => motion.clicked(now),
            Some(true) if unpaid => {
                // Still scrolling while exact copies did not pay: video carries it.
                slot.unpaid.1 = Some(now + UNPAID_FOR);
            }
            Some(true) => motion.scrolled_by_hand(now),
            Some(false) => motion.clicked(now),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests;
