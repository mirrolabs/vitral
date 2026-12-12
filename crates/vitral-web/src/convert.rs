// SPDX-License-Identifier: AGPL-3.0-only
//! Conversions between what the browser reports and what the protocol
//! carries. Plain Rust, so they are tested without a browser.

use vitral_proto::Rect;

/// The Linux input event code of the key whose `KeyboardEvent.code` is
/// `code`.
pub fn evdev(code: &str) -> Option<u32> {
    vitral_proto::keys::evdev(code)
}

/// Linux code of a mouse button from `MouseEvent.button`.
pub fn button(index: i16) -> Option<u32> {
    match index {
        0 => Some(0x110),
        1 => Some(0x112),
        2 => Some(0x111),
        _ => None,
    }
}

/// Maps a position inside the canvas element, in CSS pixels, to output
/// pixels. The picture is scaled to fit the element and centred (CSS
/// `object-fit: contain`), so positions over the bars give `None`.
pub fn to_output(at: (f64, f64), element: (f64, f64), output: (u32, u32)) -> Option<(i32, i32)> {
    to_output_within(at, element, output, 0.0)
}

/// As [`to_output`], but a position over the bars within `margin` CSS
/// pixels of the picture gives the nearest pixel of its edge: a finger
/// reaches a title bar or a taskbar at the very edge without having to
/// land on its first row of pixels.
pub fn to_output_within(
    (x, y): (f64, f64),
    (element_w, element_h): (f64, f64),
    (output_w, output_h): (u32, u32),
    margin: f64,
) -> Option<(i32, i32)> {
    let scale = shown_scale((element_w, element_h), (output_w, output_h))?;
    let (ow, oh) = (f64::from(output_w), f64::from(output_h));
    let (bar_x, bar_y) = (
        (element_w - ow * scale) / 2.0,
        (element_h - oh * scale) / 2.0,
    );
    let (px, py) = ((x - bar_x) / scale, (y - bar_y) / scale);
    let reach = margin.max(0.0) / scale;
    let inside = |p: f64, size: f64| p >= -reach && p < size + reach;
    if !inside(px, ow) || !inside(py, oh) {
        return None;
    }
    let pixel = |p: f64, size: f64| p.floor().clamp(0.0, size - 1.0) as i32;
    Some((pixel(px, ow), pixel(py, oh)))
}

/// How many CSS pixels of the element an output pixel takes, as the picture
/// is shown (`object-fit: contain`); `None` for an empty element or output.
pub fn shown_scale(
    (element_w, element_h): (f64, f64),
    (output_w, output_h): (u32, u32),
) -> Option<f64> {
    if element_w <= 0.0 || element_h <= 0.0 || output_w == 0 || output_h == 0 {
        return None;
    }
    let scale = (element_w / f64::from(output_w)).min(element_h / f64::from(output_h));
    (scale.is_finite() && scale > 0.0).then_some(scale)
}

/// The parts of `r` outside `hole`: up to four rectangles (above, below,
/// left, right), none where `hole` covers all of `r`.
pub fn outside(r: Rect, hole: Rect) -> Vec<Rect> {
    let (x0, y0) = (r.x.max(hole.x), r.y.max(hole.y));
    let (x1, y1) = (
        (r.x + r.w).min(hole.x + hole.w),
        (r.y + r.h).min(hole.y + hole.h),
    );
    if x0 >= x1 || y0 >= y1 {
        return vec![r];
    }
    let parts = [
        Rect::new(r.x, r.y, r.w, y0 - r.y),
        Rect::new(r.x, y1, r.w, r.y + r.h - y1),
        Rect::new(r.x, y0, x0 - r.x, y1 - y0),
        Rect::new(x1, y0, r.x + r.w - x1, y1 - y0),
    ];
    parts.into_iter().filter(|p| !p.is_empty()).collect()
}

/// Linux input event code for a key reported by meaning (`KeyboardEvent.key`)
/// or legacy TV/Android `keyCode` when `KeyboardEvent.code` is empty.
pub fn soft_key_evdev(key: &str, key_code: u32) -> Option<u32> {
    let code = match key {
        "Enter" | "Select" => Some("Enter"),
        "Backspace" => Some("Backspace"),
        "Tab" => Some("Tab"),
        "Escape" | "GoBack" | "BrowserBack" => Some("Escape"),
        "Delete" => Some("Delete"),
        "ArrowLeft" | "Left" => Some("ArrowLeft"),
        "ArrowRight" | "Right" => Some("ArrowRight"),
        "ArrowUp" | "Up" => Some("ArrowUp"),
        "ArrowDown" | "Down" => Some("ArrowDown"),
        "PageUp" => Some("PageUp"),
        "PageDown" => Some("PageDown"),
        "Home" => Some("Home"),
        "End" => Some("End"),
        _ => match key_code {
            13 => Some("Enter"),
            8 => Some("Backspace"),
            9 => Some("Tab"),
            27 | 461 => Some("Escape"),
            33 => Some("PageUp"),
            34 => Some("PageDown"),
            37 => Some("ArrowLeft"),
            38 => Some("ArrowUp"),
            39 => Some("ArrowRight"),
            40 => Some("ArrowDown"),
            _ => None,
        },
    }?;
    evdev(code)
}

/// Vertical wheel scroll steps (1/120 notch units) for Smart TV remote
/// channel/scroll keys that carry no standard PC keycode (`ChannelUp`,
/// `ChannelDown`, Android TV / webOS / Tizen keyCodes 427/428/166/167).
pub fn tv_remote_scroll(code: &str, key: &str, key_code: u32) -> Option<i32> {
    const STEP: i32 = 360;
    match (code, key, key_code) {
        ("ChannelUp", _, _) | (_, "ChannelUp" | "ScrollUp", _) | (_, _, 427 | 166) => Some(-STEP),
        ("ChannelDown", _, _) | (_, "ChannelDown" | "ScrollDown", _) | (_, _, 428 | 167) => {
            Some(STEP)
        }
        _ => None,
    }
}

/// Wheel movement in 1/120 steps, positive down and right, from
/// `WheelEvent` deltas and `deltaMode` (0 pixels, 1 lines, 2 pages).
pub fn wheel_steps(dx: f64, dy: f64, mode: u32) -> (i32, i32) {
    let per_unit = match mode {
        // About 15 pixels make one wheel step.
        0 => 8.0,
        1 => 120.0,
        _ => 120.0 * 10.0,
    };
    (
        (dx * per_unit).round() as i32,
        (dy * per_unit).round() as i32,
    )
}

/// Converts XRGB8888 pixels to the RGBA bytes a canvas takes.
pub fn to_rgba(pixels: &[u32], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(pixels.len() * 4);
    for p in pixels {
        out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8, 0xff]);
    }
}

/// True if `user_agent` is a phone's or a tablet's browser.
pub fn is_phone(user_agent: &str) -> bool {
    ["Android", "iPhone", "iPad", "Mobile"]
        .iter()
        .any(|word| user_agent.contains(word))
}

/// The page the sender named in `fragment` serves itself, over plain HTTP
/// on the same address (docs/browser-link.md): on the local network, so the
/// browser does not ask to reach it, though without video.
pub fn sender_page(fragment: &str) -> Option<String> {
    let (url, _) = sender_from_fragment(fragment)?;
    let address = url.strip_prefix("https://")?.strip_suffix("/link")?;
    Some(format!("http://{address}/"))
}

/// The sender a page's address names in its fragment (docs/browser-link.md),
/// `v=0&a=<host:port>&h=<fingerprint>,...`, with or without the `#`: its
/// WebTransport address and the SHA-256 fingerprints of its certificates.
pub fn sender_from_fragment(fragment: &str) -> Option<(String, Vec<Vec<u8>>)> {
    let fragment = fragment.strip_prefix('#').unwrap_or(fragment);
    let (mut version, mut address, mut hashes) = (None, None, None);
    for pair in fragment.split('&') {
        match pair.split_once('=')? {
            ("v", v) => version = Some(v),
            ("a", a) => address = Some(a),
            ("h", h) => hashes = Some(h),
            _ => {}
        }
    }
    let address = address?;
    let allowed = |c: char| c.is_ascii_alphanumeric() || ".:-[]".contains(c);
    if version != Some("0") || address.is_empty() || !address.chars().all(allowed) {
        return None;
    }
    let hashes: Vec<Vec<u8>> = hashes?
        .split(',')
        .map(base64url_decode)
        .collect::<Option<_>>()?;
    if hashes.is_empty() || hashes.iter().any(|h| h.len() != 32) {
        return None;
    }
    Some((format!("https://{address}/link"), hashes))
}

/// Decodes unpadded base64url (RFC 4648, section 5).
fn base64url_decode(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'-' => Some(62),
        b'_' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    for chunk in text.as_bytes().chunks(4) {
        if chunk.len() == 1 {
            return None;
        }
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= u32::from(value(c)?) << (18 - 6 * i);
        }
        out.extend_from_slice(&n.to_be_bytes()[1..chunk.len()]);
    }
    Some(out)
}

/// A name for this device, as people call it: the system and the browser,
/// such as "iPad · Safari", from `navigator.userAgent` and
/// `navigator.maxTouchPoints` (an iPad's Safari says it is a Mac), with the
/// device's `model` where the browser says it (Chrome does, to secure
/// pages), which tells two devices of a system apart: "Android tablet
/// SM-X200 · Chrome". A desktop Linux on an ARM processor is an "ARM board",
/// such as a Raspberry Pi or an Orange Pi: by `architecture` where the
/// browser says it (Chrome does, to secure pages; its `userAgent` names
/// x86_64 whatever the processor), else by the processor its `userAgent`
/// names (Firefox does).
pub fn device_name(user_agent: &str, touch_points: u32, model: &str, architecture: &str) -> String {
    let ua = user_agent;
    let arm = architecture == "arm"
        || ["aarch64", "armv7", "armv8", "armv6"]
            .iter()
            .any(|a| ua.contains(a));
    let system = if ua.contains("iPad") || ua.contains("Macintosh") && touch_points > 1 {
        "iPad"
    } else if ua.contains("iPhone") {
        "iPhone"
    } else if ua.contains("Android") && !ua.contains("Mobile") {
        // Android's browsers say "Mobile" on phones only.
        "Android tablet"
    } else if ua.contains("Android") {
        "Android"
    } else if ua.contains("CrOS") {
        "ChromeOS"
    } else if ua.contains("Windows") {
        "Windows"
    } else if ua.contains("Macintosh") {
        "Mac"
    } else if ua.contains("Linux") && arm {
        "ARM board"
    } else if ua.contains("Linux") {
        "Linux"
    } else {
        "Device"
    };
    let browser = if ua.contains("Edg/") {
        "Edge"
    } else if ua.contains("Firefox/") || ua.contains("FxiOS/") {
        "Firefox"
    } else if ua.contains("Chrome/") || ua.contains("CriOS/") {
        "Chrome"
    } else if ua.contains("Safari/") {
        "Safari"
    } else {
        "browser"
    };
    let model = model_name(model);
    if model.is_empty() {
        format!("{system} · {browser}")
    } else {
        format!("{system} {model} · {browser}")
    }
}

/// The longest model name kept.
const MODEL_LONGEST: usize = 24;

/// A model's name as the browser says it, kept to letters, digits, spaces
/// and a few signs, and short.
fn model_name(model: &str) -> String {
    let kept: String = model
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '+'))
        .take(MODEL_LONGEST)
        .collect();
    kept.trim().to_owned()
}

/// Longest side of the screen a sender makes for this device. High-DPI
/// tablets and 4K displays can use their native resolution up to 4K UHD.
pub const MAX_SCREEN_SIDE: f64 = 3840.0;
/// Default longest side for low-power TV sticks and Smart TV browsers (such as
/// Amazon Fire TV Stick 4K), where 4K WebCodecs decode stalls around 80-115 ms
/// per frame (~15 fps) while 1080p runs smoothly at 50-60 fps. Overridable via
/// `?max=3840`.
pub const TV_MAX_SCREEN_SIDE: f64 = 1920.0;

/// True when the browser runs on a streaming stick or Smart TV whose web video
/// pipeline benefits from a 1080p default instead of 4K.
pub fn is_tv_browser(
    user_agent: &str,
    model: &str,
    touch_points: u32,
    css_width: f64,
    css_height: f64,
    pixel_ratio: f64,
) -> bool {
    let model_upper = model.trim().to_ascii_uppercase();
    if model_upper.starts_with("AFT") {
        return true;
    }
    if [
        "Silk/",
        "Android TV",
        "BRAVIA",
        "SmartTV",
        "Tizen",
        "Web0S",
        "CrKey",
    ]
    .iter()
    .any(|token| user_agent.contains(token))
    {
        return true;
    }
    if user_agent.contains("Android") && !user_agent.contains("Mobile") {
        if touch_points == 0 {
            return true;
        }
        // Standard 4K Android TV / Fire TV dp grid (960x540 CSS at 4.0 DPR).
        let (long, short) = (css_width.max(css_height), css_width.min(css_height));
        if long <= 960.0 && short <= 540.0 && pixel_ratio >= 3.5 {
            return true;
        }
    }
    false
}

/// The screen size a sender should make for this device, from the screen's
/// size in CSS pixels and `devicePixelRatio`: its own pixels, the longer side
/// at most [`MAX_SCREEN_SIDE`], both even.
#[allow(dead_code)]
pub fn screen_size(css_width: f64, css_height: f64, pixel_ratio: f64) -> Option<(u32, u32)> {
    screen_size_with_cap(css_width, css_height, pixel_ratio, MAX_SCREEN_SIDE)
}

/// As [`screen_size`], capping the longer physical side to `max_side`.
pub fn screen_size_with_cap(
    css_width: f64,
    css_height: f64,
    pixel_ratio: f64,
    max_side: f64,
) -> Option<(u32, u32)> {
    if !(css_width >= 1.0 && css_height >= 1.0) {
        return None;
    }
    let ratio = if pixel_ratio.is_finite() && pixel_ratio > 0.0 {
        pixel_ratio
    } else {
        1.0
    };
    let (w, h) = (css_width * ratio, css_height * ratio);
    let fit = (max_side / w.max(h)).min(1.0);
    let even = |v: f64| ((v * fit / 2.0).round() as u32 * 2).max(2);
    Some((even(w), even(h)))
}

/// Converts the RGBA bytes a canvas gives back to XRGB8888 pixels; alpha is
/// dropped.
pub fn from_rgba(rgba: &[u8], out: &mut Vec<u32>) {
    out.clear();
    out.extend(
        rgba.chunks_exact(4)
            .map(|p| u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2])),
    );
}

/// True for WebGL renderers that run on the processor, where drawing
/// with WebGL is slower than with the 2D canvas.
pub fn is_software(renderer: &str) -> bool {
    let r = renderer.to_ascii_lowercase();
    [
        "swiftshader",
        "llvmpipe",
        "softpipe",
        "software",
        "microsoft basic render",
    ]
    .iter()
    .any(|s| r.contains(s))
}

#[cfg(test)]
mod tests;
