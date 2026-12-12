// SPDX-License-Identifier: AGPL-3.0-only
//! Synthetic interface pictures, made to train the built-in Zstandard
//! dictionary of `Encoding::Packed` (`vitral_codec::zstd`, made by
//! `scripts/ui-dict.sh`): prose and code set in the Geist faces the
//! application bundles, with grey or subpixel smoothing, toolbars, lists,
//! menus, tabs and forms, in light and dark themes. Nothing is captured
//! from a screen: every picture is drawn here from a seed, so a seed gives
//! the same pictures on every computer.

mod draw;
mod scenes;
mod words;

pub use draw::{Fonts, Picture, Rng, Smoothing};

use draw::{mix, rgb};

/// The colours of one picture.
pub(crate) struct Theme {
    pub(crate) bg: u32,
    pub(crate) panel: u32,
    pub(crate) fg: u32,
    pub(crate) dim: u32,
    pub(crate) border: u32,
    pub(crate) accent: u32,
    pub(crate) on_accent: u32,
    /// Keyword, string, number, comment, type, punctuation.
    pub(crate) code: [u32; 6],
}

impl Theme {
    fn new(rng: &mut Rng) -> Self {
        let dark = rng.chance(50);
        let grey = |rng: &mut Rng, lo: u32, hi: u32| {
            let v = rng.range(lo, hi) as u8;
            let tint = rng.range(0, 6) as u8;
            rgb(v, v, v.saturating_add(tint))
        };
        let hues = [
            rgb(0x1f, 0x6f, 0xeb),
            rgb(0x2e, 0x9e, 0x5b),
            rgb(0xc2, 0x41, 0x3a),
            rgb(0x8a, 0x4f, 0xd8),
            rgb(0xd9, 0x8c, 0x1f),
            rgb(0x1b, 0x9a, 0xaa),
            rgb(0xc8, 0x3f, 0x8f),
        ];
        let mut code = [0; 6];
        for c in &mut code {
            let base = *rng.pick(&hues);
            *c = if dark {
                mix(base, rgb(255, 255, 255), 0.35)
            } else {
                mix(base, rgb(0, 0, 0), 0.15)
            };
        }
        let accent = *rng.pick(&hues);
        if dark {
            let bg = grey(rng, 18, 40);
            Self {
                bg,
                panel: mix(bg, rgb(255, 255, 255), 0.06),
                fg: grey(rng, 200, 235),
                dim: grey(rng, 120, 150),
                border: mix(bg, rgb(255, 255, 255), 0.15),
                accent,
                on_accent: rgb(255, 255, 255),
                code,
            }
        } else {
            let bg = grey(rng, 238, 255);
            Self {
                bg,
                panel: mix(bg, rgb(0, 0, 0), 0.04),
                fg: grey(rng, 15, 50),
                dim: grey(rng, 100, 130),
                border: mix(bg, rgb(0, 0, 0), 0.14),
                accent,
                on_accent: rgb(255, 255, 255),
                code,
            }
        }
    }
}

/// `lo` to `hi` words.
pub(crate) fn sentence(rng: &mut Rng, lo: u32, hi: u32) -> String {
    let words = rng.range(lo, hi);
    let mut s = String::new();
    for i in 0..words {
        if i > 0 {
            s.push(' ');
        }
        s.push_str(rng.pick(words::WORDS));
        if rng.chance(6) {
            s.push(*rng.pick(&[',', '.', ':', ';']));
        }
    }
    if rng.chance(15) {
        s.push_str(&format!(" {}", rng.range(0, 99_999)));
    }
    s
}

/// A size for one picture: 1 024 to 65 536 pixels, the range the
/// dictionary is used for.
fn size(rng: &mut Rng) -> (u32, u32) {
    let h = *rng.pick(&[
        16, 18, 20, 24, 28, 32, 40, 48, 64, 80, 96, 128, 160, 200, 256,
    ]);
    let w = rng.range((1024 / h).max(32), (65_536 / h).min(1024));
    (w, h)
}

/// One picture, drawn from `rng`.
pub fn picture(rng: &mut Rng, fonts: &Fonts) -> Picture {
    let (w, h) = size(rng);
    let theme = Theme::new(rng);
    let smoothing = *rng.pick(&[Smoothing::Grey, Smoothing::Rgb, Smoothing::Bgr]);
    let mut pic = Picture::new(w, h, theme.bg);
    match rng.range(0, 6) {
        0 => scenes::prose(&mut pic, rng, fonts, &theme, smoothing),
        1 => scenes::code(&mut pic, rng, fonts, &theme, smoothing),
        2 => scenes::toolbar(&mut pic, rng, fonts, &theme, smoothing),
        3 => scenes::list(&mut pic, rng, fonts, &theme, smoothing),
        4 => scenes::menu(&mut pic, rng, fonts, &theme, smoothing),
        5 => scenes::tabs(&mut pic, rng, fonts, &theme, smoothing),
        _ => scenes::form(&mut pic, rng, fonts, &theme, smoothing),
    }
    pic
}

/// Pictures of `seed`'s series that `Encoding::Packed` would store as
/// planes (more than 16 colours), `count` of them.
pub fn pictures(seed: u64, count: usize, fonts: &Fonts) -> Vec<Picture> {
    let mut rng = Rng::new(seed);
    let mut out = Vec::with_capacity(count);
    while out.len() < count {
        let pic = picture(&mut rng, fonts);
        if pic.colours_up_to(17) > 16 {
            out.push(pic);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fonts() -> Fonts {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../vitral-app/assets/fonts");
        Fonts::load(&dir).expect("the application's fonts")
    }

    #[test]
    fn a_seed_gives_the_same_pictures_in_the_dictionary_range() {
        let fonts = fonts();
        let a = pictures(7, 12, &fonts);
        let b = pictures(7, 12, &fonts);
        for (a, b) in a.iter().zip(&b) {
            assert_eq!(a.pixels, b.pixels);
            assert!((1024..=65_536).contains(&a.pixels.len()));
            assert!(a.colours_up_to(17) > 16);
        }
        assert_ne!(pictures(8, 1, &fonts)[0].pixels, a[0].pixels);
    }
}
