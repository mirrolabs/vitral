// SPDX-License-Identifier: AGPL-3.0-only
//! Converts what the window reports (keys, pointer position, wheel) into the
//! values the protocol carries: Linux input event codes, output pixels and
//! 1/120 wheel steps; and draws the picture scaled to the window.

use winit::event::MouseScrollDelta;
use winit::keyboard::KeyCode;
use winit::window::CursorIcon;

/// Where a picture lands when scaled to fit a window and centred
/// (letterboxed).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub scale: f64,
    /// Top-left corner of the picture in the window.
    pub x: u32,
    pub y: u32,
    /// Size of the scaled picture.
    pub width: u32,
    pub height: u32,
}

impl Fit {
    pub fn new((window_w, window_h): (u32, u32), (pic_w, pic_h): (u32, u32)) -> Option<Self> {
        if window_w == 0 || window_h == 0 || pic_w == 0 || pic_h == 0 {
            return None;
        }
        let scale =
            (f64::from(window_w) / f64::from(pic_w)).min(f64::from(window_h) / f64::from(pic_h));
        let width = ((f64::from(pic_w) * scale).round() as u32).clamp(1, window_w);
        let height = ((f64::from(pic_h) * scale).round() as u32).clamp(1, window_h);
        Some(Self {
            scale,
            x: (window_w - width) / 2,
            y: (window_h - height) / 2,
            width,
            height,
        })
    }
}

/// Maps a window position to output pixels. Positions over the bars around
/// the picture map outside the output and give `None`.
pub fn to_output(
    (wx, wy): (f64, f64),
    window: (u32, u32),
    (output_w, output_h): (u32, u32),
) -> Option<(i32, i32)> {
    let fit = Fit::new(window, (output_w, output_h))?;
    let x = ((wx - f64::from(fit.x)) / fit.scale).floor();
    let y = ((wy - f64::from(fit.y)) / fit.scale).floor();
    let inside = x >= 0.0 && y >= 0.0 && x < f64::from(output_w) && y < f64::from(output_h);
    inside.then_some((x as i32, y as i32))
}

/// Draws `picture` into `target` (both XRGB8888, row-major), scaled with the
/// nearest pixel to fit and centred; the bars are black.
pub fn draw_fitted(target: &mut [u32], window: (u32, u32), picture: &[u32], pic: (u32, u32)) {
    target.fill(0);
    let Some(fit) = Fit::new(window, pic) else {
        return;
    };
    let (pic_w, pic_h) = (pic.0 as usize, pic.1 as usize);
    if picture.len() < pic_w * pic_h || target.len() < window.0 as usize * window.1 as usize {
        return;
    }
    // Same rule as `to_output`: window pixel `x` shows picture pixel
    // `floor((x - fit.x) / scale)`, sampled at the pixel centre.
    let source = |i: u32, len: usize| (((f64::from(i) + 0.5) / fit.scale) as usize).min(len - 1);
    let columns: Vec<usize> = (0..fit.width).map(|x| source(x, pic_w)).collect();
    for y in 0..fit.height {
        let src_y = source(y, pic_h);
        let src = &picture[src_y * pic_w..][..pic_w];
        let start = (fit.y + y) as usize * window.0 as usize + fit.x as usize;
        let row = &mut target[start..start + fit.width as usize];
        for (dst, &col) in row.iter_mut().zip(&columns) {
            *dst = src[col];
        }
    }
}

/// Converts a wheel movement into 1/120 steps, positive down and right. The
/// window reports positive values for scrolling up and left.
pub fn wheel_steps(delta: MouseScrollDelta) -> (i32, i32) {
    let (x, y) = match delta {
        MouseScrollDelta::LineDelta(x, y) => (f64::from(x) * 120.0, f64::from(y) * 120.0),
        // Touchpads report pixels; about 15 pixels make one wheel step.
        MouseScrollDelta::PixelDelta(p) => (p.x * 8.0, p.y * 8.0),
    };
    ((-x).round() as i32, (-y).round() as i32)
}

/// The receiver's own cursor for a CSS cursor name; unknown names give the
/// default arrow.
pub fn cursor_icon(name: &str) -> CursorIcon {
    name.parse().unwrap_or_default()
}

/// The Linux input event code of the key at the same physical position.
pub fn evdev(key: KeyCode) -> Option<u32> {
    // Key codes are named as in the W3C list, but for the logo keys.
    let name = format!("{key:?}");
    let name = match name.as_str() {
        "SuperLeft" => "MetaLeft",
        "SuperRight" => "MetaRight",
        other => other,
    };
    vitral_proto::keys::evdev(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::dpi::PhysicalPosition;

    #[test]
    fn keys_map_to_their_physical_codes() {
        assert_eq!(evdev(KeyCode::KeyA), Some(30));
        assert_eq!(evdev(KeyCode::Enter), Some(28));
        assert_eq!(evdev(KeyCode::Semicolon), Some(39));
        assert_eq!(evdev(KeyCode::ArrowUp), Some(103));
        assert_eq!(evdev(KeyCode::IntlBackslash), Some(86));
        // The logo keys are named Super here and Meta in the W3C list.
        assert_eq!(evdev(KeyCode::SuperLeft), Some(125));
        assert_eq!(evdev(KeyCode::SuperRight), Some(126));
        assert_eq!(evdev(KeyCode::Fn), None);
    }

    #[test]
    fn window_positions_map_to_output_pixels() {
        // Same size: identity.
        assert_eq!(
            to_output((10.0, 20.0), (640, 360), (640, 360)),
            Some((10, 20))
        );
        // Twice as large: halved.
        assert_eq!(
            to_output((10.0, 20.0), (1280, 720), (640, 360)),
            Some((5, 10))
        );
        // A taller window adds bars above and below: the picture is 640x360
        // centred in 640x480, so the first row starts at y = 60.
        assert_eq!(to_output((0.0, 59.0), (640, 480), (640, 360)), None);
        assert_eq!(to_output((0.0, 60.0), (640, 480), (640, 360)), Some((0, 0)));
        assert_eq!(
            to_output((639.0, 419.0), (640, 480), (640, 360)),
            Some((639, 359))
        );
        assert_eq!(to_output((0.0, 420.0), (640, 480), (640, 360)), None);
        assert_eq!(to_output((1.0, 1.0), (0, 0), (640, 360)), None);
    }

    #[test]
    fn pictures_are_scaled_and_centred() {
        // A 2x1 picture in a 4x4 window is drawn 4x2, with a black row above
        // and below.
        let mut target = vec![7; 16];
        draw_fitted(&mut target, (4, 4), &[1, 2], (2, 1));
        assert_eq!(target, [0, 0, 0, 0, 1, 1, 2, 2, 1, 1, 2, 2, 0, 0, 0, 0]);
        // A pointer over any drawn pixel maps to the picture pixel drawn there.
        for y in 0..4u32 {
            for x in 0..4u32 {
                let drawn = target[(y * 4 + x) as usize];
                match to_output((f64::from(x) + 0.5, f64::from(y) + 0.5), (4, 4), (2, 1)) {
                    Some((px, py)) => assert_eq!(drawn, [1, 2][(py * 2 + px) as usize]),
                    None => assert_eq!(drawn, 0),
                }
            }
        }
    }

    #[test]
    fn wheel_steps_point_down_for_a_scroll_down() {
        assert_eq!(
            wheel_steps(MouseScrollDelta::LineDelta(0.0, -1.0)),
            (0, 120)
        );
        assert_eq!(
            wheel_steps(MouseScrollDelta::LineDelta(1.0, 0.0)),
            (-120, 0)
        );
        let pixels = MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, -15.0));
        assert_eq!(wheel_steps(pixels), (0, 120));
    }

    #[test]
    fn cursor_names_follow_css() {
        assert_eq!(cursor_icon("text"), CursorIcon::Text);
        assert_eq!(cursor_icon("pointer"), CursorIcon::Pointer);
        assert_eq!(cursor_icon("ew-resize"), CursorIcon::EwResize);
        assert_eq!(cursor_icon("no-such-cursor"), CursorIcon::Default);
    }
}
