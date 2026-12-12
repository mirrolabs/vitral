// SPDX-License-Identifier: AGPL-3.0-only
//! The kinds of synthetic picture: prose, code, a toolbar, a list, a menu,
//! tabs and a form.

use super::draw::{mix, Fonts, Picture, Rng, Smoothing};
use super::words::{IDENTS, KEYWORDS, SHORTCUTS, WORDS};
use super::{sentence, Theme};

pub fn prose(pic: &mut Picture, rng: &mut Rng, fonts: &Fonts, t: &Theme, s: Smoothing) {
    let size = rng.range(11, 18) as f32;
    let line = (size * 1.45).round();
    let margin = rng.range(2, 16) as f32;
    let mut y = rng.range(0, 4) as f32 + size;
    let mut first = true;
    while y < pic.height as f32 + size {
        if first && rng.chance(40) {
            pic.text(
                &fonts.medium,
                size * 1.3,
                margin,
                y,
                &sentence(rng, 3, 3),
                t.fg,
                s,
            );
            y += line * 1.4;
        } else {
            let mut x = margin;
            let words = sentence(rng, 3, 14);
            x = pic.text(&fonts.sans, size, x, y, &words, t.fg, s);
            if rng.chance(30) {
                let link = sentence(rng, 1, 3);
                let end = pic.text(&fonts.sans, size, x + 4.0, y, &link, t.accent, s);
                pic.fill(
                    (x + 4.0) as i32,
                    (y + 2.0) as i32,
                    (end - x - 4.0) as u32,
                    1,
                    t.accent,
                );
            }
            y += line;
        }
        first = false;
    }
}

pub fn code(pic: &mut Picture, rng: &mut Rng, fonts: &Fonts, t: &Theme, s: Smoothing) {
    let size = rng.range(11, 15) as f32;
    let line = (size * 1.5).round();
    let gutter = if rng.chance(60) { size * 3.0 } else { 0.0 };
    let mut number = rng.range(1, 900);
    if gutter > 0.0 {
        pic.fill(0, 0, gutter as u32, pic.height, t.panel);
    }
    let current = rng.range(0, pic.height / line as u32 + 1);
    let mut y = size;
    let mut row = 0;
    while y < pic.height as f32 + size {
        if row == current {
            let band = mix(t.bg, t.accent, 0.08);
            pic.fill(
                gutter as i32,
                (y - size) as i32,
                pic.width,
                line as u32,
                band,
            );
        }
        if gutter > 0.0 {
            let n = format!("{number:>4}");
            pic.text(&fonts.mono, size, 2.0, y, &n, t.dim, s);
        }
        let mut x = gutter + 6.0 + size * 0.6 * 4.0 * rng.range(0, 3) as f32;
        for _ in 0..rng.range(1, 6) {
            let (word, c) = match rng.range(0, 7) {
                0 => (rng.pick(KEYWORDS).to_string(), t.code[0]),
                1 => (format!("\"{}\"", rng.pick(WORDS)), t.code[1]),
                2 => (rng.range(0, 4096).to_string(), t.code[2]),
                3 => (format!("// {}", sentence(rng, 3, 3)), t.code[3]),
                4 => (
                    rng.pick(&["Vec", "u32", "Option", "String", "Self"])
                        .to_string(),
                    t.code[4],
                ),
                5 => (
                    rng.pick(&["(", ");", " = ", ".", "{", "}", "::", " => "])
                        .to_string(),
                    t.code[5],
                ),
                _ => (rng.pick(IDENTS).to_string(), t.fg),
            };
            x = pic.text(&fonts.mono, size, x, y, &word, c, s) + size * 0.6;
        }
        number += 1;
        row += 1;
        y += line;
    }
}

fn button(
    pic: &mut Picture,
    fonts: &Fonts,
    t: &Theme,
    s: Smoothing,
    at: (f32, f32),
    label: &str,
    primary: bool,
) -> f32 {
    let (x, y) = at;
    let size = 12.0;
    let w = Picture::measure(&fonts.medium, size, label) + 20.0;
    let h = 24;
    if primary {
        pic.fill(x as i32, y as i32, w as u32, h, t.accent);
        pic.text(
            &fonts.medium,
            size,
            x + 10.0,
            y + 16.0,
            label,
            t.on_accent,
            s,
        );
    } else {
        pic.gradient(
            x as i32,
            y as i32,
            w as u32,
            h,
            t.panel,
            mix(t.panel, t.border, 0.4),
        );
        pic.border(x as i32, y as i32, w as u32, h, t.border);
        pic.text(&fonts.medium, size, x + 10.0, y + 16.0, label, t.fg, s);
    }
    x + w
}

pub fn toolbar(pic: &mut Picture, rng: &mut Rng, fonts: &Fonts, t: &Theme, s: Smoothing) {
    let bar = mix(t.panel, t.border, 0.3);
    pic.gradient(0, 0, pic.width, pic.height, t.panel, bar);
    pic.fill(0, pic.height as i32 - 1, pic.width, 1, t.border);
    let mut x = rng.range(2, 8) as f32;
    let y = (pic.height as f32 - 24.0) / 2.0;
    while x < pic.width as f32 {
        match rng.range(0, 3) {
            0 => {
                let c = if rng.chance(50) { t.accent } else { t.dim };
                pic.disc(x + 8.0, y + 12.0, rng.range(4, 7) as f32, c);
                x += 22.0;
            }
            1 => {
                pic.fill(x as i32 + 4, y as i32 + 2, 1, 20, t.border);
                x += 10.0;
            }
            _ => {
                let label = rng.pick(WORDS).to_string();
                x = button(pic, fonts, t, s, (x, y), &label, rng.chance(20)) + 6.0;
            }
        }
    }
}

pub fn list(pic: &mut Picture, rng: &mut Rng, fonts: &Fonts, t: &Theme, s: Smoothing) {
    let row = rng.range(20, 28);
    let size = rng.range(11, 14) as f32;
    let cols = [4.0, pic.width as f32 * 0.55, pic.width as f32 * 0.75];
    let selected = rng.range(1, pic.height / row + 1);
    let striped = rng.chance(50);
    let mut y = 0;
    let mut i = 0;
    while y < pic.height {
        let header = i == 0 && rng.chance(60);
        let (bg, fg) = if i == selected {
            (t.accent, t.on_accent)
        } else if striped && i % 2 == 1 {
            (t.panel, t.fg)
        } else {
            (t.bg, t.fg)
        };
        pic.fill(0, y as i32, pic.width, row, bg);
        let base = y as f32 + row as f32 / 2.0 + size * 0.35;
        if header {
            for (c, label) in cols.iter().zip(["Name", "Size", "Modified"]) {
                pic.text(&fonts.medium, size, *c, base, label, t.dim, s);
            }
            pic.fill(0, (y + row - 1) as i32, pic.width, 1, t.border);
        } else {
            let icon = if i == selected { t.on_accent } else { t.accent };
            pic.disc(cols[0] + 6.0, y as f32 + row as f32 / 2.0, 5.0, icon);
            pic.text(
                &fonts.sans,
                size,
                cols[0] + 16.0,
                base,
                &sentence(rng, 1, 3),
                fg,
                s,
            );
            let kb = format!("{} KB", rng.range(1, 9_999));
            pic.text(&fonts.sans, size, cols[1], base, &kb, fg, s);
            let date = format!(
                "{:02}/{:02}/20{:02} {:02}:{:02}",
                rng.range(1, 28),
                rng.range(1, 12),
                rng.range(10, 30),
                rng.range(0, 23),
                rng.range(0, 59)
            );
            pic.text(&fonts.sans, size, cols[2], base, &date, fg, s);
        }
        y += row;
        i += 1;
    }
}

pub fn menu(pic: &mut Picture, rng: &mut Rng, fonts: &Fonts, t: &Theme, s: Smoothing) {
    pic.fill(0, 0, pic.width, pic.height, t.panel);
    pic.border(0, 0, pic.width, pic.height, t.border);
    let size = rng.range(12, 14) as f32;
    let hover = rng.range(0, 6);
    let mut y = 4;
    let mut i = 0;
    while y < pic.height {
        if i > 0 && rng.chance(15) {
            pic.fill(8, y as i32 + 3, pic.width.saturating_sub(16), 1, t.border);
            y += 7;
            continue;
        }
        let (fg, dim) = if i == hover {
            pic.fill(4, y as i32, pic.width.saturating_sub(8), 24, t.accent);
            (t.on_accent, t.on_accent)
        } else {
            (t.fg, t.dim)
        };
        let base = y as f32 + 16.0;
        pic.text(&fonts.sans, size, 28.0, base, &sentence(rng, 1, 3), fg, s);
        if rng.chance(50) {
            let key = rng.pick(SHORTCUTS);
            let w = Picture::measure(&fonts.sans, size, key);
            pic.text(
                &fonts.sans,
                size,
                pic.width as f32 - w - 12.0,
                base,
                key,
                dim,
                s,
            );
        }
        y += 24;
        i += 1;
    }
}

pub fn tabs(pic: &mut Picture, rng: &mut Rng, fonts: &Fonts, t: &Theme, s: Smoothing) {
    let strip = mix(t.panel, t.border, 0.5);
    pic.fill(0, 0, pic.width, pic.height, strip);
    let active = rng.range(0, 4);
    let size = rng.range(11, 13) as f32;
    let base = (pic.height as f32 / 2.0 + size * 0.35).min(22.0);
    let mut x = 0.0;
    let mut i = 0;
    while x < pic.width as f32 {
        let label = format!(
            "{}.{}",
            rng.pick(WORDS),
            rng.pick(&["rs", "md", "txt", "json", "ts"])
        );
        let w = Picture::measure(&fonts.sans, size, &label) + 44.0;
        let (bg, fg) = if i == active {
            (t.bg, t.fg)
        } else {
            (strip, t.dim)
        };
        pic.fill(x as i32, 0, w as u32, pic.height, bg);
        pic.fill((x + w) as i32 - 1, 0, 1, pic.height, t.border);
        if i == active {
            pic.fill(x as i32, 0, w as u32, 2, t.accent);
        }
        pic.text(&fonts.sans, size, x + 12.0, base, &label, fg, s);
        pic.text(&fonts.sans, size, x + w - 20.0, base, "\u{00d7}", t.dim, s);
        x += w;
        i += 1;
    }
}

pub fn form(pic: &mut Picture, rng: &mut Rng, fonts: &Fonts, t: &Theme, s: Smoothing) {
    let size = rng.range(12, 14) as f32;
    let mut y = 4.0;
    while y < pic.height as f32 {
        let label = format!("{}:", sentence(rng, 1, 2));
        pic.text(&fonts.sans, size, 8.0, y + 16.0, &label, t.fg, s);
        let x = 8.0 + pic.width as f32 * 0.35;
        match rng.range(0, 3) {
            0 => {
                let w = (pic.width as f32 - x - 8.0).max(20.0) as u32;
                pic.fill(x as i32, y as i32, w, 24, t.bg);
                pic.border(x as i32, y as i32, w, 24, t.border);
                pic.text(
                    &fonts.sans,
                    size,
                    x + 6.0,
                    y + 16.0,
                    &sentence(rng, 2, 2),
                    t.fg,
                    s,
                );
            }
            1 => {
                pic.border(x as i32, y as i32 + 5, 14, 14, t.border);
                if rng.chance(50) {
                    pic.fill(x as i32 + 1, y as i32 + 6, 12, 12, t.accent);
                    pic.disc(x + 7.0, y + 12.0, 3.0, t.on_accent);
                }
                pic.text(
                    &fonts.sans,
                    size,
                    x + 22.0,
                    y + 16.0,
                    &sentence(rng, 2, 2),
                    t.fg,
                    s,
                );
            }
            2 => {
                let w = (pic.width as f32 - x - 16.0).max(20.0);
                pic.fill(x as i32, y as i32 + 11, w as u32, 3, t.border);
                let at = rng.range(0, 100) as f32 / 100.0 * w;
                pic.fill(x as i32, y as i32 + 11, at as u32, 3, t.accent);
                pic.disc(x + at, y + 12.5, 7.0, t.accent);
            }
            _ => {
                button(
                    pic,
                    fonts,
                    t,
                    s,
                    (x, y),
                    rng.pick(&["Apply", "Save", "Browse..."]),
                    true,
                );
            }
        }
        y += 32.0;
    }
}
