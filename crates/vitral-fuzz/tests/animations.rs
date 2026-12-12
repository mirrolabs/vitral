// SPDX-License-Identifier: AGPL-3.0-only
//! A desktop's animations sent as a sender sends them, with every feature on:
//! after each frame the receiver shows what the screen shows.

use vitral_engine::{Engine, EngineConfig, Placement};
use vitral_proto::{caps, Rect};
use vitral_receiver_core::{Limits, Receiver};

const W: u32 = 512;
const H: u32 = 320;
const OUTPUT: u16 = 0;
const SCREEN: u32 = 1;
/// A frame every 16 ms, on the sender's clock in microseconds.
const FRAME_US: u64 = 16_667;

/// A pixel of a desktop with flat areas, gradients and lines of "text".
fn desktop(x: u32, y: u32) -> u32 {
    let band = (y / 40) % 3;
    let base = match band {
        0 => 0x20_30_40 + (x / 8),
        1 => 0x50_50_50,
        _ => 0x10_10_10 + ((x + y) / 16) * 0x01_01_01,
    };
    let text = (y % 12 < 7) && ((x * 7 + y * 3) % 11 < 4) && (x % 64 > 8);
    if text {
        0xE0_E0_E0
    } else {
        base
    }
}

/// A menu's or window's own picture, at its pixel (`x`, `y`).
fn panel(x: u32, y: u32, seed: u32) -> u32 {
    let row = y / 18;
    let text = (y % 18 > 4) && (y % 18 < 13) && ((x * 5 + row * seed) % 13 < 6) && x > 10;
    if y < 2 || x < 2 {
        0x80_80_80
    } else if text {
        0x20_20_20
    } else if row % 4 == (seed % 4) {
        0xC8_D8_F0
    } else {
        0xF0_F0_F0
    }
}

/// Fades `p` towards black by `alpha` of 256.
fn dim(p: u32, alpha: u32) -> u32 {
    let c = |s: u32| (((p >> s) & 0xFF) * alpha / 256) << s;
    c(16) | c(8) | c(0)
}

/// What the screen shows at frame `t`, and where the moving window is.
fn scene(t: u32) -> (Vec<u32>, Option<Rect>) {
    let mut px: Vec<u32> = (0..H)
        .flat_map(|y| (0..W).map(move |x| desktop(x, y)))
        .collect();
    let put = |px: &mut Vec<u32>, rx: i32, ry: i32, w: u32, h: u32, f: &dyn Fn(u32, u32) -> u32| {
        for y in 0..h {
            for x in 0..w {
                let (sx, sy) = (rx + x as i32, ry + y as i32);
                if sx >= 0 && sy >= 0 && (sx as u32) < W && (sy as u32) < H {
                    px[(sy as u32 * W + sx as u32) as usize] = f(x, y);
                }
            }
        }
    };
    let mut window = None;
    // A menu sliding down, staying, and closing; three times.
    let cycle = t % 40;
    if t < 120 && cycle < 24 {
        let (mw, mh) = (200, 180);
        let y = if cycle < 10 {
            20 - (mh as i32) * (10 - cycle as i32) / 10
        } else {
            20
        };
        put(&mut px, 60, y, mw, mh, &|x, y| panel(x, y, 3));
    }
    // A window dragged right.
    if (120..150).contains(&t) {
        let x = 20 + (t - 120) as i32 * 7;
        put(&mut px, x, 140, 160, 100, &|x, y| panel(x, y, 5));
        window = Some(Rect::new(x as u32, 140, 160, 100));
    }
    // A window minimised: shrinking towards the bottom.
    if (150..162).contains(&t) {
        let k = 162 - t;
        let (w, h) = (16 * k + 8, 10 * k + 4);
        let (x, y) = (300 - (w as i32) / 2, 300 - h as i32);
        put(&mut px, x, y, w, h, &|x, y| {
            panel(x * 192 / w.max(1), y * 120 / h.max(1), 7)
        });
    }
    // A dialog's shadow dimming the screen, and lifting.
    if (165..175).contains(&t) {
        let a = if t < 170 {
            256 - (t - 164) * 24
        } else {
            256 - (175 - t) * 24
        };
        for p in px.iter_mut() {
            *p = dim(*p, a);
        }
    }
    // A page scrolled by 9 rows a frame, with a spinner inside.
    if (180..200).contains(&t) {
        let off = (t - 180) * 9;
        put(&mut px, 0, 0, W, H, &|x, y| desktop(x, y + off));
        put(&mut px, 200, 100, 24, 24, &|x, y| {
            0x00_80_00 + ((x + y + t) % 9) * 0x10
        });
    }
    (px, window)
}

/// The rows and columns where `a` and `b` differ, as one rectangle.
fn changed(a: &[u32], b: &[u32]) -> Option<Rect> {
    let (mut x0, mut y0, mut x1, mut y1) = (W, H, 0, 0);
    for y in 0..H {
        for x in 0..W {
            let i = (y * W + x) as usize;
            if a[i] != b[i] {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    (x1 > x0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
}

fn read(px: &[u32], r: Rect) -> Vec<u32> {
    (r.y..r.y + r.h)
        .flat_map(|y| (r.x..r.x + r.w).map(move |x| px[(y * W + x) as usize]))
        .collect()
}

/// The largest difference of a colour between `a` and `b`, and where.
fn worst(a: &[u32], b: &[u32]) -> (u32, u32, u32) {
    let mut out = (0, 0, 0);
    for (i, (&p, &q)) in a.iter().zip(b).enumerate() {
        let d = [16, 8, 0]
            .iter()
            .map(|s| ((p >> s) & 0xFF).abs_diff((q >> s) & 0xFF))
            .max()
            .unwrap_or(0);
        if d > out.0 {
            out = (d, i as u32 % W, i as u32 / W);
        }
    }
    out
}

#[test]
fn the_receiver_shows_the_screen_through_animations() {
    let mut engine = Engine::new(EngineConfig {
        max_update_bytes: 32 << 10,
        ..EngineConfig::default()
    });
    let limits = Limits {
        max_cache_bytes: 64 << 20,
        max_layers: 8,
        max_outputs: 2,
    };
    let mut receiver = Receiver::with_caps(limits, caps::ALL & !caps::VIDEO);
    receiver.handle(engine.hello()).unwrap();
    engine.accept_hello(&receiver.hello()).unwrap();
    engine.set_rough(true);
    engine.add_output(OUTPUT, W, H, 60_000).unwrap();
    engine.create_layer(SCREEN, OUTPUT, W, H).unwrap();
    let placement = Placement {
        x: 0,
        y: 0,
        z: 0,
        visible: true,
    };
    engine.place_layer(SCREEN, placement).unwrap();
    let (mut shown, mut window) = scene(0);
    engine
        .update_layer(SCREEN, Rect::new(0, 0, W, H), &shown)
        .unwrap();
    let mut bad = Vec::new();
    for t in 0..230u32 {
        let now = u64::from(t) * FRAME_US;
        let (px, moved) = scene(t);
        if let (Some(was), Some(now)) = (window, moved) {
            let new = read(&px, now);
            let _ = engine
                .copy_if_moved(SCREEN, was, now.x, now.y, &new)
                .unwrap();
        }
        window = moved;
        if let Some(r) = changed(&shown, &px) {
            engine.update_layer(SCREEN, r, &read(&px, r)).unwrap();
        }
        engine.refine(now).unwrap();
        for msg in engine.commit(OUTPUT, now).unwrap() {
            receiver.handle(msg).unwrap();
        }
        let seen = &receiver.output(OUTPUT).unwrap().pixels;
        let (d, x, y) = worst(seen, &px);
        if d > 2 {
            bad.push(format!("frame {t}: {d} shades off at {x},{y}"));
        }
        shown = px;
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
