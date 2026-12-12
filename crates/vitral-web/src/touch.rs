// SPDX-License-Identifier: AGPL-3.0-only
//! Fingers on the picture, turned into what a desktop understands, as on a
//! phone. A desktop shown on a phone is small, so a finger's tremble must not
//! become a drag, and a finger that slides should scroll, not select:
//!
//! - a tap clicks where it touched; held over [`LONG_MS`], it right-clicks;
//! - a finger that slides scrolls, and a quick slide goes on by itself
//!   ([`Act::Fling`]), slowing down; where the computer scrolls as a
//!   touchpad's fingers do ([`Touch::set_finger_scroll`]), the slide goes
//!   as its distance ([`Act::Scroll`]) and its end ([`Act::ScrollEnd`]),
//!   and the computer's programs go on by themselves; a finger that touches
//!   while they may still go on stops them, and does not click;
//! - a finger held still over [`LONG_MS`], then moved, drags from where it
//!   touched (moving a window, selecting text);
//! - two fingers that tap right-click; two fingers that pinch zoom (Ctrl
//!   and the wheel, as browsers and documents take it). The page keeps two
//!   fingers for itself, to enlarge the picture on the device, and gives
//!   [`Touch`] one finger at a time.

/// How far a finger may move, in CSS pixels, and still tap.
pub const SLOP: f64 = 10.0;
/// How long a finger held still makes a right click or starts a drag, in
/// milliseconds.
pub const LONG_MS: f64 = 450.0;
/// Wheel units for a pixel of the output the finger slides over: one step
/// (120) scrolls about 60 pixels on a desktop.
const SCROLL: f64 = 2.0;
/// How much two fingers must spread or close for one step of zoom.
const ZOOM_STEP: f64 = 0.12;
/// How long two fingers may rest and still tap, in milliseconds.
const TWO_TAP_MS: f64 = 350.0;
/// Minimum sample interval used for velocity estimation (ms), preventing
/// coalesced sub-frame browser bursts from spiking velocity.
const MIN_SAMPLE_MS: f64 = 4.0;
/// Exponential moving-average weight applied to each new move sample.
const SPEED_ALPHA: f64 = 0.4;
/// Maximum age (ms) of the last move sample before lifting still flings.
const FLING_FRESH_MS: f64 = 60.0;
/// Maximum fling speed in wheel units per millisecond (~0.8 wheel notches per
/// 16 ms tick), capping runaway inertia from noisy touch samples.
pub const MAX_FLING_SPEED: f64 = 6.0;
/// The speed, in output pixels a millisecond, above which a finger that
/// lifts lets the computer's programs go on scrolling (the page's fling
/// starts above the same speed).
const COASTS_ABOVE: f64 = 0.3 / SCROLL;
/// How long, in milliseconds, the computer's programs may go on scrolling
/// after a finger lifts: about 2.5 s measured for GTK, less for Chromium.
const COAST_MS: f64 = 2500.0;

/// The left and right buttons, and the left Ctrl key, as Linux names them.
pub const LEFT: u32 = 0x110;
pub const RIGHT: u32 = 0x111;
pub const CTRL: u32 = 29;

/// What to send to the sender.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    /// The pointer goes there, in output pixels.
    Move(i32, i32),
    Press(u32),
    Release(u32),
    /// A key, by its Linux code, pressed or released.
    Key(u32, bool),
    /// The wheel: horizontal and vertical, in wheel units (120 a step).
    Wheel(i32, i32),
    /// Scrolling goes on by itself at this speed, in wheel units a
    /// millisecond, slowing down.
    Fling(f64, f64),
    /// The content moves with the finger, as a touchpad's fingers scroll
    /// it: horizontal and vertical, in output pixels; positive values
    /// scroll right and down.
    Scroll(f64, f64),
    /// The finger that scrolled lifted: the computer's programs may go on
    /// by themselves. Sent alone when a finger touches, it stops them.
    ScrollEnd,
}

/// A finger: where it touched, on the output and on the page (CSS pixels),
/// where it is, when it touched, and when it was last seen.
#[derive(Debug, Clone, Copy)]
struct Finger {
    id: i32,
    start: (i32, i32),
    page: (f64, f64),
    at: (i32, i32),
    since: f64,
    seen: f64,
    /// Its last speed, in output pixels a millisecond.
    speed: (f64, f64),
    /// It touched to stop the content going on: it does not click.
    stopped: bool,
}

#[derive(Debug, Clone, Copy)]
enum Gesture {
    /// One finger, not moved far yet.
    Pending(Finger),
    Scrolling(Finger),
    Dragging(Finger),
    /// Two fingers: their distance when the second touched, the zoom steps
    /// made, and whether they moved too far to tap.
    Two {
        first: Finger,
        second: Finger,
        spread: f64,
        steps: i32,
        moved: bool,
    },
    /// What is left of a gesture until every finger lifts.
    Ending,
}

/// The fingers on the picture.
#[derive(Debug, Default)]
pub struct Touch {
    gesture: Option<Gesture>,
    /// The computer scrolls by a finger's distance (`FingerScroll`) rather
    /// than by the wheel.
    finger_scroll: bool,
    /// Until when (ms) the computer's programs may go on scrolling.
    coasting: Option<f64>,
}

fn finger(id: i32, at: (i32, i32), page: (f64, f64), now: f64) -> Finger {
    Finger {
        id,
        start: at,
        page,
        at,
        since: now,
        seen: now,
        speed: (0.0, 0.0),
        stopped: false,
    }
}

fn distance(a: (i32, i32), b: (i32, i32)) -> f64 {
    f64::from(a.0 - b.0).hypot(f64::from(a.1 - b.1))
}

/// What a slide from `from` to `to` scrolls: the content follows the
/// finger, so a finger going up scrolls down. As far as the finger went
/// with `finger_scroll`; in wheel units otherwise.
fn slide(finger_scroll: bool, from: (i32, i32), to: (i32, i32)) -> Act {
    let pixels = |a: i32, b: i32| f64::from(a - b);
    if finger_scroll {
        return Act::Scroll(pixels(from.0, to.0), pixels(from.1, to.1));
    }
    let units = |a: i32, b: i32| (pixels(a, b) * SCROLL).round() as i32;
    Act::Wheel(units(from.0, to.0), units(from.1, to.1))
}

impl Touch {
    /// Whether the computer scrolls by a finger's distance, as a touchpad's
    /// fingers do, and lets its programs go on once the finger lifts: then
    /// a slide is [`Act::Scroll`] and [`Act::ScrollEnd`], and the page does
    /// not fling.
    pub fn set_finger_scroll(&mut self, on: bool) {
        self.finger_scroll = on;
    }

    /// The end of a finger's scrolling, where `gesture` is one and the
    /// computer scrolls by fingers.
    fn scroll_end(&self, gesture: Option<Gesture>) -> Vec<Act> {
        if self.finger_scroll && matches!(gesture, Some(Gesture::Scrolling(_))) {
            vec![Act::ScrollEnd]
        } else {
            Vec::new()
        }
    }

    /// A finger `id` touches the output at `at`, the page at `page`, at
    /// `now` (ms).
    pub fn down(&mut self, id: i32, at: (i32, i32), page: (f64, f64), now: f64) -> Vec<Act> {
        match self.gesture {
            None => {
                // Touched while the content goes on: it stops, as on a
                // phone, before the pointer moves to another window.
                let stops = self.coasting.take().is_some_and(|until| now < until);
                let touched = Finger {
                    stopped: stops,
                    ..finger(id, at, page, now)
                };
                self.gesture = Some(Gesture::Pending(touched));
                let stop = stops.then_some(Act::ScrollEnd);
                stop.into_iter().chain([Act::Move(at.0, at.1)]).collect()
            }
            Some(Gesture::Pending(first)) | Some(Gesture::Scrolling(first)) => {
                let ended = self.scroll_end(self.gesture);
                let second = finger(id, at, page, now);
                self.gesture = Some(Gesture::Two {
                    first,
                    second,
                    spread: distance(first.at, at).max(1.0),
                    steps: 0,
                    moved: false,
                });
                ended
            }
            _ => Vec::new(),
        }
    }

    /// The finger `id` moved to `at`, on the page at `page`, at `now` (ms).
    pub fn moved(&mut self, id: i32, at: (i32, i32), page: (f64, f64), now: f64) -> Vec<Act> {
        let by_fingers = self.finger_scroll;
        let Some(gesture) = self.gesture.as_mut() else {
            return Vec::new();
        };
        match gesture {
            Gesture::Pending(f) if f.id == id => {
                if (page.0 - f.page.0).hypot(page.1 - f.page.1) <= SLOP {
                    return Vec::new();
                }
                let held = now - f.since >= LONG_MS;
                let from = f.at;
                follow(f, at, now);
                if held {
                    let f = *f;
                    *gesture = Gesture::Dragging(f);
                    // The drag starts where the finger touched.
                    vec![Act::Press(LEFT), Act::Move(at.0, at.1)]
                } else {
                    *gesture = Gesture::Scrolling(*f);
                    vec![slide(by_fingers, from, at)]
                }
            }
            Gesture::Scrolling(f) if f.id == id => {
                let from = f.at;
                follow(f, at, now);
                vec![slide(by_fingers, from, at)]
            }
            Gesture::Dragging(f) if f.id == id => {
                follow(f, at, now);
                vec![Act::Move(at.0, at.1)]
            }
            Gesture::Two {
                first,
                second,
                spread,
                steps,
                moved,
            } => {
                for f in [&mut *first, &mut *second] {
                    if f.id == id {
                        if (page.0 - f.page.0).hypot(page.1 - f.page.1) > SLOP {
                            *moved = true;
                        }
                        follow(f, at, now);
                    }
                }
                // One step of zoom for each step the spread grew or shrank.
                let ratio = distance(first.at, second.at).max(1.0) / *spread;
                let wanted = (ratio.ln() / (1.0 + ZOOM_STEP).ln()) as i32;
                let mut acts = Vec::new();
                while *steps != wanted {
                    let closer = wanted < *steps;
                    *steps += if closer { -1 } else { 1 };
                    // Ctrl and the wheel: up zooms in, down zooms out.
                    let units = if closer { 120 } else { -120 };
                    acts.extend([
                        Act::Key(CTRL, true),
                        Act::Wheel(0, units),
                        Act::Key(CTRL, false),
                    ]);
                }
                acts
            }
            _ => Vec::new(),
        }
    }

    /// The finger `id` lifted at `now` (ms).
    pub fn up(&mut self, id: i32, now: f64) -> Vec<Act> {
        let Some(gesture) = self.gesture else {
            return Vec::new();
        };
        match gesture {
            Gesture::Pending(f) if f.id == id => {
                self.gesture = None;
                if f.stopped {
                    return Vec::new();
                }
                let button = if now - f.since >= LONG_MS {
                    RIGHT
                } else {
                    LEFT
                };
                vec![
                    Act::Move(f.start.0, f.start.1),
                    Act::Press(button),
                    Act::Release(button),
                ]
            }
            Gesture::Scrolling(f) if f.id == id => {
                self.gesture = None;
                if self.finger_scroll {
                    // The computer's programs go on by themselves, from
                    // the speed they saw, if it still moved.
                    let moving =
                        now - f.seen < FLING_FRESH_MS && f.speed.0.hypot(f.speed.1) > COASTS_ABOVE;
                    self.coasting = moving.then_some(now + COAST_MS);
                    return vec![Act::ScrollEnd];
                }
                // A finger that was still moving when it lifted flings,
                // attenuated by any brief pause before lifting and capped so
                // noisy bursts never cause runaway scrolling.
                let pause = (now - f.seen).max(0.0);
                if pause < FLING_FRESH_MS {
                    let decay = 1.0 - pause / FLING_FRESH_MS;
                    let (vx, vy) = (-f.speed.0 * SCROLL * decay, -f.speed.1 * SCROLL * decay);
                    let mag = vx.hypot(vy);
                    if mag > 0.3 {
                        let scale = if mag > MAX_FLING_SPEED {
                            MAX_FLING_SPEED / mag
                        } else {
                            1.0
                        };
                        return vec![Act::Fling(vx * scale, vy * scale)];
                    }
                }
                Vec::new()
            }
            Gesture::Dragging(f) if f.id == id => {
                self.gesture = None;
                vec![Act::Release(LEFT)]
            }
            Gesture::Two {
                first,
                second,
                steps,
                moved,
                ..
            } if first.id == id || second.id == id => {
                self.gesture = Some(Gesture::Ending);
                let tapped = !moved && steps == 0 && now - first.since < TWO_TAP_MS;
                if tapped {
                    vec![
                        Act::Move(first.start.0, first.start.1),
                        Act::Press(RIGHT),
                        Act::Release(RIGHT),
                    ]
                } else {
                    Vec::new()
                }
            }
            Gesture::Ending => {
                self.gesture = None;
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// The browser took the finger `id` away: a drag ends, a scroll ends,
    /// nothing clicks.
    pub fn cancel(&mut self, id: i32) -> Vec<Act> {
        let gesture = self.gesture.take();
        let dragging = matches!(gesture, Some(Gesture::Dragging(f)) if f.id == id);
        if dragging {
            vec![Act::Release(LEFT)]
        } else {
            self.scroll_end(gesture)
        }
    }

    /// Ends any active gesture when the page loses focus, releasing a drag
    /// and ending a scroll.
    pub fn cancel_all(&mut self) -> Vec<Act> {
        let gesture = self.gesture.take();
        if matches!(gesture, Some(Gesture::Dragging(_))) {
            vec![Act::Release(LEFT)]
        } else {
            self.scroll_end(gesture)
        }
    }
}

/// Moves `f` to `at` at `now`, smoothing its speed with an exponential moving
/// average so a single noisy sub-frame burst cannot launch a runaway fling.
fn follow(f: &mut Finger, at: (i32, i32), now: f64) {
    let dt = (now - f.seen).max(0.0);
    let elapsed = dt.max(MIN_SAMPLE_MS);
    let sample = (
        f64::from(at.0 - f.at.0) / elapsed,
        f64::from(at.1 - f.at.1) / elapsed,
    );
    f.speed = if (f.speed.0 == 0.0 && f.speed.1 == 0.0) || dt > 100.0 {
        sample
    } else {
        (
            f.speed.0 * (1.0 - SPEED_ALPHA) + sample.0 * SPEED_ALPHA,
            f.speed.1 * (1.0 - SPEED_ALPHA) + sample.1 * SPEED_ALPHA,
        )
    };
    f.at = at;
    f.seen = now;
}

#[cfg(test)]
mod tests;
