// SPDX-License-Identifier: AGPL-3.0-only
//! Video layers drawn straight: each decoded picture comes from the link
//! side as the decoder handed it over, and goes to its place on the GPU
//! (with WebGL) or on the canvas, without being copied to memory. With
//! WebGL, the cursor is drawn again over them, and the page draws at every
//! animation frame while a screen is shown, so it never dozes.

use std::cell::RefCell;
use std::collections::HashMap;

use js_sys::Array;
use vitral_proto::Rect;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::CanvasRenderingContext2d;

use super::{number, running, Drawing, Page};
use crate::bridge;

#[wasm_bindgen(raw_module = "./video.js")]
extern "C" {
    /// Draws a decoded picture on a 2D canvas, only in the tiles `mask`
    /// names if it is not null, and closes it.
    #[wasm_bindgen(js_name = paintFrame)]
    fn paint_frame(
        context: &CanvasRenderingContext2d,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        frame: &JsValue,
        mask: &JsValue,
    );
}

thread_local! {
    /// Where the videos drawn straight on a 2D canvas show, as the link
    /// side said it ([`bridge::VIDEO_MASK`]).
    static CANVAS_MASKS: RefCell<HashMap<u32, Array>> = RefCell::new(HashMap::new());
}

/// True for the messages of videos drawn straight and of the cursor drawn
/// over them, which [`Page::on_video`] takes.
pub(super) fn drawn_over(tag: &str) -> bool {
    [
        bridge::VIDEO,
        bridge::VIDEO_PLACE,
        bridge::VIDEO_GONE,
        bridge::VIDEO_MASK,
        bridge::CURSOR_AT,
    ]
    .contains(&tag)
}

/// Presents the picture at an animation frame; if the page is busy then, at
/// the next one, so that a present asked for always happens.
fn present_at_frame() {
    let Some(page) = running() else {
        return;
    };
    let Ok(mut p) = page.try_borrow_mut() else {
        bridge::animation_frame(present_at_frame);
        return;
    };
    p.present_now();
}

/// How long the link side waits at most to hear that a picture was shown,
/// in milliseconds: three frames of a 60 Hz screen. A browser that gives a
/// page it shows no animation frame for longer must not hold the link.
const SHOWN_WITHIN_MS: i32 = 50;

/// Says the pictures given [`SHOWN_WITHIN_MS`] ago shown, though no present
/// came since.
fn shown_at_last() {
    if let Some(page) = running() {
        if let Ok(mut p) = page.try_borrow_mut() {
            p.pictures_shown_late();
        }
    }
}

impl Page {
    /// Schedules a WebGL present on the next animation frame, coalescing
    /// multiple updates arriving within the same vsync interval.
    pub(super) fn schedule_present(&mut self) {
        if self.raf_pending || !matches!(self.drawing, Drawing::Gl(_)) {
            return;
        }
        self.raf_pending = true;
        bridge::animation_frame(present_at_frame);
    }

    fn present_now(&mut self) {
        self.raf_pending = false;
        let zoom = self.cursor_zoom() as f32;
        if let Drawing::Gl(surface) = &mut self.drawing {
            if !surface.lost() {
                // The cursor follows the size the picture is shown at.
                if let Some(c) = &self.cursor {
                    surface.zoom_cursor(zoom, c.hot, c.density);
                }
                surface.present();
                self.cadence.presented(bridge::now());
            }
        }
        self.pictures_shown();
        if std::mem::take(&mut self.pending_reveal) {
            self.start_reveal();
        }
        // While a screen is shown, the page draws at every animation frame,
        // changed or not, as it does while the computer's pointer moves over
        // it: a phone left without a touch or a change otherwise lets its
        // GPU and the browser's drawing doze, and the first menu opened
        // after a while comes slower than the next, until they wake. The
        // browser stops animation frames while the page is hidden.
        if self.output.is_some() {
            self.schedule_present();
        }
    }

    /// Tells the link side that the video pictures given since the last
    /// present were shown ([`bridge::VIDEO_SHOWN`]): after a present, and
    /// when the page hides, which presents no more.
    pub(super) fn pictures_shown(&mut self) {
        for (layer, _) in std::mem::take(&mut self.unshown) {
            self.post_link(bridge::message(bridge::VIDEO_SHOWN, &[layer.into()]));
        }
    }

    /// Says shown the pictures given [`SHOWN_WITHIN_MS`] ago that no
    /// present showed; a picture given since waits for its own present, or
    /// as long. Said shown with the older ones, a picture given a moment
    /// ago was replaced by the next before any present showed it.
    fn pictures_shown_late(&mut self) {
        let before = bridge::now() - f64::from(SHOWN_WITHIN_MS) + 1.0;
        let (late, recent): (Vec<_>, Vec<_>) = std::mem::take(&mut self.unshown)
            .into_iter()
            .partition(|&(_, given)| given <= before);
        self.unshown = recent;
        for (layer, _) in late {
            self.post_link(bridge::message(bridge::VIDEO_SHOWN, &[layer.into()]));
        }
        if !self.unshown.is_empty() {
            let late = Closure::once_into_js(shown_at_last);
            bridge::set_timeout(late.unchecked_ref(), SHOWN_WITHIN_MS);
        }
    }

    /// Gives the GPU the cursor's picture, to draw over the picture and
    /// videos drawn straight.
    pub(super) fn cursor_to_gpu(&mut self) {
        let zoom = self.cursor_zoom() as f32;
        match (&mut self.drawing, &self.cursor) {
            (Drawing::Gl(surface), Some(c)) => {
                surface.set_cursor(c.width, c.height, &c.rgba);
                surface.zoom_cursor(zoom, c.hot, c.density);
                self.schedule_present();
            }
            // On a 2D canvas, on a layer of its own ([`super::pointer`]).
            (Drawing::Canvas(_), cursor) => {
                super::pointer::show(
                    &self.document,
                    &self.canvas,
                    cursor.as_ref(),
                    super::pointer::at(),
                );
            }
            _ => {}
        }
    }

    /// A picture, a move or the end of a video layer drawn straight
    /// ([`bridge::VIDEO`], [`bridge::VIDEO_PLACE`], [`bridge::VIDEO_GONE`]).
    pub(super) fn on_video(&mut self, tag: &str, args: &Array) {
        let layer = number(args, 0);
        let area = Rect {
            x: number(args, 1),
            y: number(args, 2),
            w: number(args, 3),
            h: number(args, 4),
        };
        let mut gl_updated = false;
        if tag == bridge::VIDEO {
            super::canvas::slowed(area);
            self.picture_changed();
            // The link side may send the next picture once this one is
            // presented, so that each shows for a frame of the screen: two
            // that come together, as after a pause of the link, show one
            // after the other, not the second in place of the first. A
            // page that presents nothing, hidden or without WebGL, has
            // shown or closed the picture now.
            let presents = matches!(&self.drawing, Drawing::Gl(s) if !s.lost());
            if presents && !self.document.hidden() {
                if self.unshown.is_empty() {
                    let late = Closure::once_into_js(shown_at_last);
                    bridge::set_timeout(late.unchecked_ref(), SHOWN_WITHIN_MS);
                }
                self.unshown.push((layer, bridge::now()));
            } else {
                self.post_link(bridge::message(bridge::VIDEO_SHOWN, &[layer.into()]));
            }
        }
        match (tag, &mut self.drawing) {
            (bridge::VIDEO, Drawing::Gl(surface)) if !surface.lost() => {
                surface.show_video(layer, area, &args.get(5));
                self.cadence.picture();
                gl_updated = true;
            }
            (bridge::VIDEO, Drawing::Gl(_)) => {
                bridge::close_frame(&args.get(5));
            }
            (bridge::VIDEO, Drawing::Canvas(context)) => {
                let mask = CANVAS_MASKS
                    .with(|m| m.borrow().get(&layer).map(JsValue::from))
                    .unwrap_or(JsValue::NULL);
                paint_frame(context, area.x, area.y, area.w, area.h, &args.get(5), &mask);
            }
            (bridge::VIDEO_MASK, Drawing::Gl(surface)) => {
                let bits = js_sys::Uint8Array::new(&args.get(4)).to_vec();
                // The tile, columns and rows, as `area` read them.
                surface.set_video_mask(layer, area.x, area.y, area.w, &bits);
                gl_updated = true;
            }
            (bridge::VIDEO_MASK, Drawing::Canvas(_)) => {
                CANVAS_MASKS.with(|m| {
                    let mut m = m.borrow_mut();
                    if area.x == 0 {
                        m.remove(&layer);
                    } else {
                        m.insert(layer, args.clone());
                    }
                });
            }
            (bridge::VIDEO_PLACE, Drawing::Gl(surface)) => {
                surface.place_video(layer, area);
                gl_updated = true;
            }
            (bridge::CURSOR_AT, Drawing::Gl(surface)) => {
                let shown = args.get(0).as_bool().unwrap_or(false);
                let at = (args.get(1).as_f64(), args.get(2).as_f64());
                let at = match at {
                    (Some(x), Some(y)) if shown => Some((x as i32, y as i32)),
                    _ => None,
                };
                surface.place_cursor(at);
                gl_updated = true;
            }
            (bridge::CURSOR_AT, Drawing::Canvas(_)) => {
                let shown = args.get(0).as_bool().unwrap_or(false);
                let at = (args.get(1).as_f64(), args.get(2).as_f64());
                let at = match at {
                    (Some(x), Some(y)) if shown => Some((x as i32, y as i32)),
                    _ => None,
                };
                super::pointer::show(&self.document, &self.canvas, self.cursor.as_ref(), at);
            }
            (bridge::VIDEO_GONE, Drawing::Gl(surface)) => {
                surface.drop_video(layer);
                gl_updated = true;
            }
            (bridge::VIDEO_GONE, Drawing::Canvas(_)) => {
                CANVAS_MASKS.with(|m| m.borrow_mut().remove(&layer));
            }
            _ => {}
        }
        if gl_updated {
            self.schedule_present();
        }
    }
}
