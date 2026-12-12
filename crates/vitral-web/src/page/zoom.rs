// SPDX-License-Identifier: AGPL-3.0-only
//! Two fingers enlarge the picture on the device, as in a phone's photos:
//! spreading them first fills the screen without bars, then brings the
//! picture nearer, to reach elements too small for a finger; closing them
//! goes back to the whole picture, and dragging both moves the view
//! ([`crate::view`]). Two fingers never reach the computer, save a quick
//! tap with both, which right-clicks; a quick tap with three opens or
//! closes the device's keyboard. On the whole picture one finger
//! touches the computer; on an enlarged one, as in a phone's photos, one
//! finger that slides moves the view, a tap clicks and a finger held still
//! right-clicks, where the view shows them.
//!
//! The view follows the fingers at once, with no easing; it eases only
//! when it moves by itself, as when the keyboard opens.

use std::collections::{BTreeMap, BTreeSet};

use vitral_proto::touch;
use wasm_bindgen::JsCast;
use web_sys::PointerEvent;

use super::Page;
use crate::bridge;
use crate::touch::{Act, LEFT, LONG_MS, RIGHT, SLOP};
use crate::view::{self, View};

/// The most the picture is enlarged.
const MOST: f64 = 8.0;

thread_local! {
    /// The scale last said in the log ([`Page::say_scale`]).
    static SAID_SCALE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}
/// The most typing enlarges the picture: not at all. The view only moves
/// so that the field written in shows above the device's keyboard; two
/// fingers enlarge it, as ever.
const TYPING_MOST: f64 = 1.0;
/// How long two fingers may rest and still tap, in milliseconds, and how
/// far they may move, in CSS pixels.
const TAP_MS: f64 = 300.0;
const TAP_SLOP: f64 = 12.0;

/// Two fingers on the picture, and the view they make.
#[derive(Debug)]
pub(super) struct Zoom {
    /// The view the fingers left; the whole picture at first.
    pub(super) view: View,
    /// Fingers on the picture, by pointer id, where they are on the page.
    fingers: BTreeMap<i32, (f64, f64)>,
    /// The pinch under way: the view, where the fingers were and when.
    pinch: Option<Pinch>,
    /// Fingers that took part in a pinch: nothing they do reaches the
    /// computer until they lift.
    done: BTreeSet<i32>,
    /// One finger on an enlarged picture.
    one: Option<One>,
    /// True while the view is the one typing chose, which follows the
    /// field written in; a view the fingers chose stays.
    pub(super) for_typing: bool,
}

/// One finger on an enlarged picture: where it touched the page and the
/// computer, where it was last, when, and whether it moves the view.
#[derive(Debug, Clone, Copy)]
struct One {
    id: i32,
    start: (f64, f64),
    last: (f64, f64),
    on_output: Option<(i32, i32)>,
    since: f64,
    moving: bool,
}

#[derive(Debug, Clone, Copy)]
struct Pinch {
    view: View,
    from: ((f64, f64), f64),
    since: f64,
    /// Where the first finger touched the computer, for a tap's click.
    first: Option<(i32, i32)>,
    moved: bool,
    /// The most fingers on the picture at once.
    most: usize,
}

impl Default for Zoom {
    fn default() -> Self {
        Self {
            view: View::WHOLE,
            fingers: BTreeMap::new(),
            pinch: None,
            done: BTreeSet::new(),
            one: None,
            for_typing: false,
        }
    }
}

impl Zoom {
    /// True when any transient touch finger is currently tracked.
    pub(super) fn has_fingers(&self) -> bool {
        !self.fingers.is_empty()
            || self.pinch.is_some()
            || !self.done.is_empty()
            || self.one.is_some()
    }

    /// Drops transient finger state when focus is lost, keeping the view.
    pub(super) fn clear_fingers(&mut self) {
        self.fingers.clear();
        self.pinch = None;
        self.done.clear();
        self.one = None;
    }

    /// The middle of the first two fingers, and how far apart they are.
    fn measure(&self) -> Option<((f64, f64), f64)> {
        let mut at = self.fingers.values();
        let (a, b) = (at.next()?, at.next()?);
        let middle = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        Some((middle, (a.0 - b.0).hypot(a.1 - b.1)))
    }
}

impl Page {
    /// Takes a finger of `e` doing `phase` when it makes or ends two
    /// fingers on the picture; true then, and the event goes no further.
    pub(super) fn zoom_finger(&mut self, e: &PointerEvent, phase: u8) -> bool {
        if e.pointer_type() != "touch" {
            return false;
        }
        let id = e.pointer_id();
        let at = (f64::from(e.client_x()), f64::from(e.client_y()));
        match phase {
            touch::DOWN => {
                self.zoom.fingers.insert(id, at);
                if self.zoom.pinch.is_some() || self.zoom.fingers.len() > 2 {
                    self.zoom.done.insert(id);
                    let count = self.zoom.fingers.len();
                    if let Some(pinch) = self.zoom.pinch.as_mut() {
                        pinch.most = pinch.most.max(count);
                    }
                    return true;
                }
                if self.zoom.fingers.len() < 2 {
                    return self.one_down(e, id, at);
                }
                // A second finger: what the first began is no tap.
                self.zoom.one = None;
                let first = self.keyboard.touched;
                // What the first finger began on the computer is taken back.
                self.take_back_fingers();
                self.zoom.done.extend(self.zoom.fingers.keys());
                let from = self.zoom.measure();
                self.zoom.pinch = from.map(|from| Pinch {
                    view: self.zoom.view,
                    from,
                    since: js_sys::Date::now(),
                    first,
                    moved: false,
                    most: 2,
                });
                true
            }
            touch::MOVE => {
                if self.zoom.fingers.contains_key(&id) {
                    self.zoom.fingers.insert(id, at);
                }
                if let Some(one) = self.zoom.one.filter(|o| o.id == id) {
                    self.one_moved(one, at);
                    return true;
                }
                if !self.zoom.done.contains(&id) {
                    return false;
                }
                if let (Some(pinch), Some(now)) = (self.zoom.pinch, self.zoom.measure()) {
                    self.follow_pinch(pinch, now);
                }
                true
            }
            _ => {
                self.zoom.fingers.remove(&id);
                if let Some(one) = self.zoom.one.take().filter(|o| o.id == id) {
                    if phase == touch::UP && !one.moving {
                        self.one_tapped(one);
                    }
                    return true;
                }
                if !self.zoom.done.remove(&id) {
                    return false;
                }
                if let Some(pinch) = self.zoom.pinch.take() {
                    let quick = js_sys::Date::now() - pinch.since < TAP_MS;
                    if !pinch.moved && quick && phase == touch::UP {
                        if pinch.most >= 3 {
                            self.three_fingers_tapped();
                        } else {
                            self.right_click(pinch.first);
                        }
                    }
                    let size = self.element_size();
                    if let Some(v) = view::settled(self.zoom.view, size, self.size) {
                        self.zoom.view = v;
                    }
                    self.show_view(true);
                }
                true
            }
        }
    }

    /// The view as the fingers of `pinch` are `now`.
    fn follow_pinch(&mut self, mut pinch: Pinch, now: ((f64, f64), f64)) {
        let apart = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).hypot(a.1 - b.1);
        pinch.moved |=
            apart(now.0, pinch.from.0) > TAP_SLOP || (now.1 - pinch.from.1).abs() > TAP_SLOP;
        self.zoom.pinch = Some(pinch);
        let size = self.element_size();
        if let Some(v) = view::pinched(pinch.view, pinch.from, now, size, self.size, MOST) {
            self.zoom.view = v;
            self.zoom.for_typing = false;
            self.show_view(false);
        }
    }

    /// One finger touched: on an enlarged picture it is held back from the
    /// computer until it is known to tap or to move the view.
    fn one_down(&mut self, e: &PointerEvent, id: i32, at: (f64, f64)) -> bool {
        if self.zoom.view == View::WHOLE {
            return false;
        }
        let on_output = self.position(e);
        self.keyboard.touched = on_output.or(self.keyboard.touched);
        self.zoom.one = Some(One {
            id,
            start: at,
            last: at,
            on_output,
            since: js_sys::Date::now(),
            moving: false,
        });
        true
    }

    /// One finger moved on an enlarged picture: past a tap's reach, the view
    /// follows it.
    fn one_moved(&mut self, mut one: One, at: (f64, f64)) {
        let far = (at.0 - one.start.0).hypot(at.1 - one.start.1) > SLOP;
        one.moving |= far;
        if one.moving {
            let by = (at.0 - one.last.0, at.1 - one.last.1);
            let size = self.element_size();
            if let Some(v) = view::panned(self.zoom.view, by, size, self.size) {
                self.zoom.view = v;
                self.zoom.for_typing = false;
                self.show_view(false);
            }
            one.last = at;
        }
        self.zoom.one = Some(one);
    }

    /// One finger lifted where it touched: a click there, or a right click
    /// if it was held; while typing, the view goes where it tapped.
    fn one_tapped(&mut self, one: One) {
        let Some((x, y)) = one.on_output else {
            return;
        };
        if js_sys::Date::now() - one.since >= LONG_MS {
            self.right_click(Some((x, y)));
        } else if self.fingers.taken {
            self.tap_finger((x, y));
        } else {
            self.act(&[Act::Move(x, y), Act::Press(LEFT), Act::Release(LEFT)]);
        }
        if self.zoom.for_typing {
            self.refresh_view();
        }
    }

    /// Shows the view: at once while fingers move it, eased otherwise.
    pub(super) fn show_view(&self, eased: bool) {
        let style = self.canvas.style();
        let _ = style.set_property("transition", if eased { "" } else { "none" });
        let _ = style.set_property("transform", &self.zoom.view.css());
        super::pointer::follow(&self.zoom.view.css(), eased);
    }

    /// Chooses the view again: while typing, unless fingers chose one, about
    /// the field written in; once typing ends, the whole picture again if
    /// typing chose it; and always kept within the picture's edges, as the
    /// page changes size.
    pub(super) fn refresh_view(&mut self) {
        let size = self.element_size();
        let typing = self.typing();
        // Where text goes: the text cursor, where the computer says it;
        // else where a finger last touched, the field just tapped: many
        // programs, web browsers among them, draw their own text cursor,
        // and the computer has none to say.
        let point = self.keyboard.caret.or(self.keyboard.touched);
        let ours = self.zoom.view == View::WHOLE || self.zoom.for_typing;
        if let (true, true, Some(point)) = (typing, ours, point) {
            if let Some(v) = view::typing(size, self.seen_height(), self.size, point, TYPING_MOST) {
                self.zoom.view = v;
                self.zoom.for_typing = true;
            }
        } else if self.zoom.for_typing && (!typing || point.is_none()) {
            self.zoom.view = View::WHOLE;
            self.zoom.for_typing = false;
        } else if let Some(v) = view::panned(self.zoom.view, (0.0, 0.0), size, self.size) {
            self.zoom.view = v;
        }
        self.show_view(true);
        self.say_scale();
    }

    /// Says in the sender's log, when it changes, how many of the device's
    /// pixels each of the picture's takes, the whole picture shown: text
    /// is sharpest pixel for pixel, and drawn again a little smaller or
    /// larger (the browser's bars taking room) it softens.
    fn say_scale(&mut self) {
        let (w, h) = self.element_size();
        let ratio = self.window.device_pixel_ratio();
        let Some(fit) = crate::convert::shown_scale((w, h), self.size) else {
            return;
        };
        let scale = fit * ratio;
        let line = format!(
            "vitral: the picture shows at {:.1} % of its pixels ({}x{} in {w:.0}x{h:.0} CSS \
             pixels, {ratio:.2} device pixels each){}",
            scale * 100.0,
            self.size.0,
            self.size.1,
            if (scale - 1.0).abs() < 0.005 {
                ": pixel for pixel"
            } else {
                ": resampled"
            }
        );
        if SAID_SCALE.with(|s| s.replace(line.clone())) != line {
            self.post_link(bridge::message(bridge::NOTE, &[line.into()]));
        }
    }

    /// Follows the text cursor while typing, when it nears the edges of
    /// what the view shows: the view does not move with every letter. When
    /// it goes, the view goes back to where a finger last touched.
    pub(super) fn follow_caret(&mut self) {
        let Some(caret) = self.keyboard.caret else {
            if self.zoom.for_typing {
                self.refresh_view();
            }
            return;
        };
        let size = self.element_size();
        let ours = self.zoom.view == View::WHOLE || self.zoom.for_typing;
        let seen = (size, self.seen_height());
        if self.typing() && ours && !view::shows_well(self.zoom.view, seen, self.size, caret) {
            self.zoom.for_typing = true;
            self.refresh_view();
        }
    }

    /// How much of the canvas shows above the device's keyboard while
    /// typing, in CSS pixels from its top: the keyboard comes over the page,
    /// which keeps its size ([`Page::place_over_keyboard`]).
    pub(super) fn seen_height(&self) -> f64 {
        let full = f64::from(self.canvas.client_height());
        if !self.typing() {
            return full;
        }
        let seen = web_sys::window()
            .and_then(|w| w.visual_viewport())
            .map_or(full, |v| v.height() + v.offset_top());
        let above_keyboard = full - super::device_keyboard::reported_height_now();
        seen.min(full).min(above_keyboard).max(1.0)
    }

    /// The height of what covers the bottom of the page, the device's
    /// keyboard, in CSS pixels.
    pub(super) fn keyboard_height(&self) -> f64 {
        let Some(window) = web_sys::window() else {
            return 0.0;
        };
        let (Some(v), Ok(inner)) = (window.visual_viewport(), window.inner_height()) else {
            return 0.0;
        };
        let inner = inner.as_f64().unwrap_or(0.0);
        let reported = super::device_keyboard::reported_height(&window);
        super::device_keyboard::covering(inner - v.height() - v.offset_top(), reported)
    }

    /// How much of the window the device's keyboard covers, in CSS pixels
    /// at no zoom: unlike the visible part of the page, it does not change
    /// when the page is zoomed.
    pub(super) fn keyboard_cover(&self) -> f64 {
        let Some(window) = web_sys::window() else {
            return 0.0;
        };
        let (Some(v), Ok(inner)) = (window.visual_viewport(), window.inner_height()) else {
            return 0.0;
        };
        let inner = inner.as_f64().unwrap_or(0.0);
        let reported = super::device_keyboard::reported_height(&window);
        super::device_keyboard::covering(inner - v.height() * v.scale(), reported)
    }

    /// Tells the page's style the device's keyboard's height
    /// (`--keyboard`), so that the corner menu sits just above it, as the
    /// keyboard comes over the page.
    pub(super) fn place_over_keyboard(&self) {
        let below = self.keyboard_height();
        if let Some(root) = self.document.document_element() {
            let style = root.unchecked_ref::<web_sys::HtmlElement>().style();
            let _ = style.set_property("--keyboard", &format!("{below:.0}px"));
        }
    }

    /// The canvas element's size, before any view.
    pub(super) fn element_size(&self) -> (f64, f64) {
        (
            f64::from(self.canvas.client_width()),
            f64::from(self.canvas.client_height()),
        )
    }

    /// Ends what fingers began on the computer, without effect.
    fn take_back_fingers(&mut self) {
        let ids: Vec<i32> = self.zoom.fingers.keys().copied().collect();
        let mut acts = Vec::new();
        for id in ids {
            self.take_back_finger(id);
            acts.extend(self.touch.cancel(id));
        }
        self.act(&acts);
    }

    /// A right click where the first finger touched.
    fn right_click(&mut self, at: Option<(i32, i32)>) {
        let Some((x, y)) = at else {
            return;
        };
        self.act(&[Act::Move(x, y), Act::Press(RIGHT), Act::Release(RIGHT)]);
    }
}
