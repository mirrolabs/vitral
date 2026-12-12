// SPDX-License-Identifier: AGPL-3.0-only
//! The receivers' input, played on this computer through the system's own
//! input injection (enigo: SendInput on Windows, XTest on X11), in a thread
//! of its own.

mod tab_shortcut;
mod touch_pace;

use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(not(windows))]
use enigo::Coordinate;
use enigo::{Axis, Button, Direction, Enigo, Keyboard, Mouse, Settings};
use vitral_proto::{touch, Message};
use vitral_sender::screen::Input;
use vitral_sender::Result;

use crate::cross_screen::{CrossDrag, TouchSample};
use crate::fingers::{Player, Screen, SystemClock};
use crate::keys::{self, Press};
use crate::pen::{Desktop, Stylus};
use crate::place::Place;
use touch_pace::{coalesce_queued_moves, touch_gap, touch_pace_wait, wait_for_touch_slot};

/// One wheel step, in the protocol's units.
const STEP: i32 = 120;
/// How often a pen that stays still is said to be there still; fingers are
/// the [`Player`]'s.
const HELD_EVERY: Duration = Duration::from_millis(100);

/// Sends input to the thread that plays it.
pub struct Injector {
    to: Sender<Message>,
}

impl Injector {
    /// Starts playing input on the monitor at `place`, where it is at each
    /// message.
    pub fn start(place: Arc<Place>) -> Result<Self> {
        let enigo = Enigo::new(&Settings::default()).map_err(|e| e.to_string())?;
        let (to, from) = mpsc::channel();
        thread::Builder::new()
            .name("input".into())
            .spawn(move || play(enigo, &place, &from))?;
        Ok(Self { to })
    }
}

impl Input for Injector {
    fn deliver(&self, msg: Message) -> Result<()> {
        self.to
            .send(msg)
            .map_err(|_| "the input thread stopped".into())
    }
}

/// A monitor on the desktop: its top-left corner and its size, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Area {
    /// The desktop pixel a receiver points at, at `x`, `y` on the monitor:
    /// inside the monitor, whatever the receiver sent.
    pub fn point(self, x: i32, y: i32) -> (i32, i32) {
        let last = |size: u32| {
            i32::try_from(size)
                .unwrap_or(i32::MAX)
                .saturating_sub(1)
                .max(0)
        };
        (
            self.x.saturating_add(x.clamp(0, last(self.width))),
            self.y.saturating_add(y.clamp(0, last(self.height))),
        )
    }
}

/// Plays what arrives until the senders are gone; a failed injection is
/// reported and the next one tried. Fingers go to the desktop as touches
/// ([`crate::fingers`]), timed as a touch screen's, and said to be there
/// again while they touch, whatever else arrives. Queued `MOVE` bursts for
/// the same finger are coalesced and paced at [`touch_pace::MOVE_TOUCH_GAP`] so Windows never computes runaway
/// inertia from sub-millisecond synthetic timestamps. A pen goes to the
/// desktop as a pen ([`crate::pen`]), its queued samples thinned.
fn play(mut enigo: Enigo, place: &Place, from: &Receiver<Message>) {
    let mut wheel = (0, 0);
    let mut fingers = Player::new(Screen::new(), SystemClock::new());
    let mut stylus = Stylus::new(Desktop::new());
    let mut pending: VecDeque<Message> = VecDeque::new();
    let mut last_touch: Option<Instant> = None;
    let mut cross_drag = CrossDrag::default();
    let mut layout: (Vec<Area>, Option<Instant>) = (Vec::new(), None);
    #[cfg(windows)]
    let touch_timer = vitral_win32::timer::HighResTimer::new();
    loop {
        // Fingers held still are said to be there, and the log's summary
        // said, even while other input keeps arriving.
        if !fingers.tick() {
            cross_drag.reset();
        }
        for line in fingers.lines() {
            eprintln!("{line}");
        }
        let msg = if let Some(queued) = pending.pop_front() {
            queued
        } else {
            let pen = stylus.touches().then_some(HELD_EVERY);
            let wait = match (fingers.wait(), pen) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            let next = match wait {
                None => from.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(wait) => from.recv_timeout(wait),
            };
            match next {
                Ok(msg) => msg,
                Err(RecvTimeoutError::Timeout) => {
                    if stylus.touches() {
                        stylus.play_held(place.area());
                    }
                    if !fingers.is_empty() {
                        last_touch = Some(Instant::now());
                    }
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        };
        if let Message::Pen { .. } = msg {
            // What waits already queues behind it, to be thinned with it.
            pending.extend(from.try_iter());
            for sample in vitral_engine::pen::thin(msg, &mut pending) {
                stylus.play(&sample, place.area());
            }
            continue;
        }
        if let Message::Touch {
            id,
            phase,
            mut x,
            mut y,
            mut size,
            ..
        } = msg
        {
            if phase == touch::MOVE {
                coalesce_queued_moves(id, &mut x, &mut y, &mut size, &mut pending, from);
            }
            let min_gap = touch_gap(phase, !fingers.is_empty());
            if let Some(wait) = touch_pace_wait(last_touch, Instant::now(), min_gap) {
                #[cfg(windows)]
                wait_for_touch_slot(
                    id,
                    phase,
                    &mut x,
                    &mut y,
                    &mut size,
                    &mut pending,
                    from,
                    wait,
                    &touch_timer,
                );
                #[cfg(not(windows))]
                wait_for_touch_slot(
                    id,
                    phase,
                    &mut x,
                    &mut y,
                    &mut size,
                    &mut pending,
                    from,
                    wait,
                );
            }
            let now = Instant::now();
            let area = place.area();
            let active_count = if phase == touch::DOWN {
                fingers.count() + 1
            } else {
                fingers.count().max(1)
            };
            let sample = TouchSample {
                id,
                phase,
                active_fingers: active_count,
                at: (x, y),
            };
            if cross_drag.wants_monitors(sample, area)
                && layout
                    .1
                    .is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_secs(2))
            {
                layout = (monitor_areas(), Some(now));
            }
            let at = cross_drag.map(sample, area, &layout.0, now);
            fingers.shown(&place.name(), area);
            let ok = fingers.event(id, phase, at, u32::from(size), &mut |pt| {
                let _ = place_point(&mut enigo, pt);
            });
            if !ok {
                cross_drag.reset();
            }
            for line in fingers.lines() {
                eprintln!("{line}");
            }
            last_touch = Some(Instant::now());
            continue;
        }
        if let Message::Key {
            key: tab_shortcut::CTRL_LEFT,
            pressed: true,
        } = msg
        {
            pending.extend(from.try_iter());
            if let Some(combo) = tab_shortcut::take(&mut pending) {
                tab_shortcut::play(&mut enigo, place.area(), combo);
                continue;
            }
        }
        if let Err(e) = one(&mut enigo, place.area(), &mut wheel, msg) {
            say!("input: {e}");
        }
    }
    stylus.away(place.area());
}

/// Current monitor rectangles on the desktop for cross-screen touch handoff.
#[cfg(windows)]
fn monitor_areas() -> Vec<Area> {
    vitral_win32::display::monitor_rects()
        .into_iter()
        .map(|(x, y, width, height)| Area {
            x,
            y,
            width,
            height,
        })
        .collect()
}

/// Current monitor rectangles on the desktop for cross-screen touch handoff.
#[cfg(not(windows))]
fn monitor_areas() -> Vec<Area> {
    crate::capture::monitors()
        .map(|list| {
            list.into_iter()
                .map(|(_, s)| Area {
                    x: s.x,
                    y: s.y,
                    width: s.width,
                    height: s.height,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn one(
    enigo: &mut Enigo,
    area: Area,
    wheel: &mut (i32, i32),
    msg: Message,
) -> std::result::Result<(), enigo::InputError> {
    match msg {
        Message::PointerMotion { x, y, .. } => place_point(enigo, area.point(x, y)),
        Message::PointerButton { button, pressed } => {
            let Some(button) = mouse_button(button) else {
                return Ok(());
            };
            let direction = if pressed {
                Direction::Press
            } else {
                Direction::Release
            };
            enigo.button(button, direction)
        }
        Message::PointerAxis {
            horizontal,
            vertical,
        } => {
            // Whole wheel steps; what is left waits for the next motion.
            wheel.0 += horizontal;
            wheel.1 += vertical;
            let (h, v) = (wheel.0 / STEP, wheel.1 / STEP);
            wheel.0 -= h * STEP;
            wheel.1 -= v * STEP;
            if v != 0 {
                enigo.scroll(v, Axis::Vertical)?;
            }
            if h != 0 {
                enigo.scroll(h, Axis::Horizontal)?;
            }
            Ok(())
        }
        // Characters as they are, whatever the keyboard layout (Unicode
        // input on Windows).
        Message::Text { text } => enigo.text(&text),
        Message::Key { key, pressed } => {
            if pressed && keys::opens_start(key) {
                start_on(area);
            }
            let direction = if pressed {
                Direction::Press
            } else {
                Direction::Release
            };
            match keys::press(key) {
                Some(Press::Raw(code)) => enigo.raw(code, direction),
                Some(Press::Named(named)) => enigo.key(named, direction),
                None => Ok(()),
            }
        }
        _ => Ok(()),
    }
}

/// Brings the taskbar of the monitor at `area` to the front, so that the
/// Start menu the Windows key opens comes there, not on the main monitor.
#[cfg(windows)]
fn start_on(area: Area) {
    let Area {
        x,
        y,
        width,
        height,
    } = area;
    if !vitral_win32::taskbar::bring_forward(x, y, width, height) {
        say!(
            "input: no taskbar of this monitor came to the front, so the Start \
             menu may open on another (Settings, Personalisation, Taskbar: show it on all displays)"
        );
    }
}

#[cfg(not(windows))]
fn start_on(_: Area) {}

/// The button of a Linux button code.
/// Places the pointer at `at` on the desktop. On Windows, by the pixel, on
/// any monitor; elsewhere (X11, for tests) through the input injection.
#[cfg(windows)]
fn place_point(_: &mut Enigo, (x, y): (i32, i32)) -> std::result::Result<(), enigo::InputError> {
    if !vitral_win32::pointer::place(x, y) {
        return Err(enigo::InputError::Simulate(
            "the pointer could not be placed",
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
fn place_point(
    enigo: &mut Enigo,
    (x, y): (i32, i32),
) -> std::result::Result<(), enigo::InputError> {
    enigo.move_mouse(x, y, Coordinate::Abs)
}

fn mouse_button(code: u32) -> Option<Button> {
    Some(match code {
        0x110 => Button::Left,
        0x111 => Button::Right,
        0x112 => Button::Middle,
        0x113 => Button::Back,
        0x114 => Button::Forward,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_receiver_points_only_inside_its_monitor() {
        let area = Area {
            x: 1920,
            y: -100,
            width: 1280,
            height: 800,
        };
        assert_eq!(area.point(10, 20), (1930, -80));
        assert_eq!(area.point(-5000, 99_999), (1920, 699));
        assert_eq!(area.point(i32::MAX, i32::MIN), (3199, -100));
    }
}
