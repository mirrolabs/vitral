// SPDX-License-Identifier: AGPL-3.0-only
//! A finger's slide on a device ([`Message::FingerScroll`]) as a touchpad's
//! scrolling on a wlroots desktop: the virtual pointer's scrolling from
//! fingers (`axis_source` finger), by the distance the finger moved, ended
//! by `axis_stop` when it lifts.
//!
//! The distance comes in the pixels of the monitor's pictures, which are its
//! mode's; programs scroll in the desktop's logical pixels, the mode's
//! divided by the monitor's scale. Programs scroll a multiple of that, their
//! gain ([`super::programs`]), by which it is divided too: so the content
//! under the finger moves as far as the finger did, at any scale. A program
//! that takes fingers' scrolling goes on by itself after `axis_stop`
//! (kinetic scrolling), slowing down, as with a touchpad.

use vitral_proto::{finger_scroll, Message};
use wayland_client::protocol::wl_pointer::Axis;

/// The smallest and largest scale taken from what the compositor says; a
/// value outside these is a mistake, and 1 is used instead.
const SCALES: std::ops::RangeInclusive<f64> = 0.25..=8.0;

/// One request to the virtual pointer, before its frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Scroll {
    /// Scrolls `axis` by this many logical pixels.
    By(Axis, f64),
    /// The scrolling on `axis` ends.
    Stop(Axis),
}

/// The scale of a monitor whose mode is `mode` pixels and which takes
/// `logical` pixels of the desktop's layout: their ratio, by area, which a
/// rotated monitor keeps. 1 where either is unknown.
pub(super) fn scale(mode: (u32, u32), logical: Option<(i32, i32)>) -> f64 {
    let Some((w, h)) = logical.filter(|&(w, h)| w > 0 && h > 0) else {
        return 1.0;
    };
    let pixels = f64::from(mode.0) * f64::from(mode.1);
    let scale = (pixels / (f64::from(w) * f64::from(h))).sqrt();
    if SCALES.contains(&scale) {
        scale
    } else {
        1.0
    }
}

/// The requests that play `msg`, a [`Message::FingerScroll`], on a monitor
/// at `scale` for a program of `gain`: none for any other message.
pub(super) fn requests(msg: &Message, scale: f64, gain: f64) -> Vec<Scroll> {
    let Message::FingerScroll {
        phase,
        horizontal,
        vertical,
        ..
    } = *msg
    else {
        return Vec::new();
    };
    let axes = [
        (Axis::HorizontalScroll, horizontal),
        (Axis::VerticalScroll, vertical),
    ];
    if phase == finger_scroll::END {
        return axes.map(|(axis, _)| Scroll::Stop(axis)).to_vec();
    }
    // An axis that did not move is left out: a distance of 0 would be an
    // `axis_stop` for programs.
    axes.into_iter()
        .filter(|&(_, amount)| amount != 0)
        .map(|(axis, amount)| Scroll::By(axis, logical(amount, scale) / gain))
        .collect()
}

/// `amount`, in 1/[`finger_scroll::UNIT`] of the monitor's pixels, in
/// logical pixels on a monitor at `scale`.
pub(super) fn logical(amount: i32, scale: f64) -> f64 {
    f64::from(amount) / f64::from(finger_scroll::UNIT) / scale
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNIT: i32 = finger_scroll::UNIT;

    fn moved(horizontal: i32, vertical: i32) -> Message {
        Message::FingerScroll {
            output: 0,
            phase: finger_scroll::MOVE,
            horizontal,
            vertical,
        }
    }

    #[test]
    fn a_monitor_s_scale_is_its_mode_over_its_size_in_the_layout() {
        assert_eq!(scale((1920, 1080), Some((1920, 1080))), 1.0);
        assert!((scale((1280, 720), Some((853, 480))) - 1.5).abs() < 0.002);
        assert_eq!(scale((2400, 1600), Some((1200, 800))), 2.0);
        // Rotated: the layout's width is the mode's height.
        assert_eq!(scale((2400, 1600), Some((800, 1200))), 2.0);
        // Unknown, or nonsense: 1.
        assert_eq!(scale((1920, 1080), None), 1.0);
        assert_eq!(scale((1920, 1080), Some((0, 1080))), 1.0);
        assert_eq!(scale((1920, 1080), Some((10, 10))), 1.0);
    }

    #[test]
    fn a_finger_s_pixels_become_logical_pixels_at_100_150_and_200_percent() {
        // 300 of the monitor's pixels across, 60 up.
        let msg = moved(300 * UNIT, -60 * UNIT);
        let want = |scale: f64| {
            vec![
                Scroll::By(Axis::HorizontalScroll, 300.0 / scale),
                Scroll::By(Axis::VerticalScroll, -60.0 / scale),
            ]
        };
        assert_eq!(requests(&msg, 1.0, 1.0), want(1.0));
        assert_eq!(requests(&msg, 1.5, 1.0), want(1.5));
        assert_eq!(requests(&msg, 2.0, 1.0), want(2.0));
        assert_eq!(
            requests(&msg, 1.5, 1.0)[0],
            Scroll::By(Axis::HorizontalScroll, 200.0)
        );
        assert_eq!(
            requests(&msg, 2.0, 1.0)[1],
            Scroll::By(Axis::VerticalScroll, -30.0)
        );
        // Fractions of a pixel are kept.
        assert_eq!(logical(UNIT / 2, 1.0), 0.5);
        assert_eq!(logical(3 * UNIT / 4, 1.5), 0.5);
    }

    #[test]
    fn the_program_s_gain_divides_the_distance() {
        // 360 pixels of a monitor at 150 %: 240 logical pixels, which
        // Chromium (12) and GTK 4 (2.5) scroll 12 and 2.5 times.
        let msg = moved(0, 360 * UNIT);
        assert_eq!(
            requests(&msg, 1.5, 12.0),
            [Scroll::By(Axis::VerticalScroll, 20.0)]
        );
        assert_eq!(
            requests(&msg, 1.5, 2.5),
            [Scroll::By(Axis::VerticalScroll, 96.0)]
        );
    }

    #[test]
    fn an_axis_that_did_not_move_is_left_out() {
        assert_eq!(
            requests(&moved(0, 9 * UNIT), 1.5, 1.0),
            [Scroll::By(Axis::VerticalScroll, 6.0)]
        );
        assert_eq!(requests(&moved(0, 0), 1.0, 1.0), []);
    }

    #[test]
    fn the_lift_stops_both_axes() {
        let lifted = Message::FingerScroll {
            output: 0,
            phase: finger_scroll::END,
            horizontal: 0,
            vertical: 0,
        };
        assert_eq!(
            requests(&lifted, 1.5, 1.0),
            [
                Scroll::Stop(Axis::HorizontalScroll),
                Scroll::Stop(Axis::VerticalScroll)
            ]
        );
    }

    #[test]
    fn other_messages_make_no_scrolling() {
        let wheel = Message::PointerAxis {
            horizontal: 0,
            vertical: 120,
        };
        assert_eq!(requests(&wheel, 1.0, 1.0), []);
    }
}
