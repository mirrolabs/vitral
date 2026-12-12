// SPDX-License-Identifier: AGPL-3.0-only
//! Several screens (spec section 5.19): with `--monitors`, every monitor
//! attached is a screen of the sender, its output shown full screen on it,
//! as a display adapter with several ports would; with `--screens`, the
//! screens are given, for tests and for a receiver without a window. Which
//! output each screen shows, and the screens' order and identifiers.

// Without a window, only the screens given are used.
#![cfg_attr(not(feature = "window"), allow(dead_code))]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use vitral_proto::{Screen, MAX_DIMENSION, MAX_SCREENS, SCREEN_SCALES};

/// A monitor, as the windowing library says it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub x: i32,
    pub y: i32,
    pub primary: bool,
}

/// The screens of `monitors`, each with the index of its monitor: the
/// primary one first, the others left to right, then top to bottom,
/// numbered from 0 in that order; at most [`MAX_SCREENS`], of sizes the
/// protocol carries.
pub fn of_monitors(monitors: &[Monitor]) -> Vec<(usize, Screen)> {
    let side = |v: u32| (1..=MAX_DIMENSION).contains(&v);
    let mut sorted: Vec<(usize, &Monitor)> = monitors
        .iter()
        .enumerate()
        .filter(|(_, m)| side(m.width) && side(m.height))
        .collect();
    sorted.sort_by_key(|(_, m)| (!m.primary, m.x, m.y));
    sorted
        .into_iter()
        .take(MAX_SCREENS)
        .enumerate()
        .map(|(id, (index, m))| {
            let screen = Screen {
                id: id as u16,
                width: m.width,
                height: m.height,
                scale: scale_percent(m.scale),
                x: m.x,
                y: m.y,
            };
            (index, screen)
        })
        .collect()
}

/// A scale factor in percent, within what the protocol carries.
fn scale_percent(scale: f64) -> u16 {
    let percent = if scale.is_finite() {
        (scale * 100.0).round()
    } else {
        100.0
    };
    (percent as u16).clamp(*SCREEN_SCALES.start(), *SCREEN_SCALES.end())
}

/// Parses `--screens`: screens separated by commas, each
/// `WIDTHxHEIGHT[@SCALE%][+X+Y]`, such as `1920x1080,1280x1024@125%+1920+0`;
/// without a position, each is placed right of the one before.
pub fn parse(text: &str) -> Result<Vec<Screen>, String> {
    let mut screens = Vec::new();
    let mut right = 0i32;
    for (id, item) in text.split(',').enumerate() {
        let bad = || format!("{item:?} is not WIDTHxHEIGHT[@SCALE%][+X+Y]");
        let (size, place) = match item.find('+') {
            Some(at) => (&item[..at], Some(&item[at + 1..])),
            None => (item, None),
        };
        let (size, scale) = match size.split_once('@') {
            Some((size, scale)) => (
                size,
                scale.trim_end_matches('%').parse().map_err(|_| bad())?,
            ),
            None => (size, 100),
        };
        let (width, height) = size.split_once('x').ok_or_else(bad)?;
        let (width, height): (u32, u32) = (
            width.parse().map_err(|_| bad())?,
            height.parse().map_err(|_| bad())?,
        );
        let (x, y) = match place {
            Some(place) => {
                let (x, y) = place.split_once('+').ok_or_else(bad)?;
                (x.parse().map_err(|_| bad())?, y.parse().map_err(|_| bad())?)
            }
            None => (right, 0),
        };
        right = x.saturating_add_unsigned(width);
        screens.push(Screen {
            id: id as u16,
            width,
            height,
            scale,
            x,
            y,
        });
    }
    if !vitral_proto::valid_screens(&screens) {
        return Err(format!(
            "--screens takes 1 to {MAX_SCREENS} screens of 1 to {MAX_DIMENSION} pixels a side, scaled 50 to 400 %"
        ));
    }
    Ok(screens)
}

/// The output `screen` shows, of those the sender configured: the one of
/// its identifier; on the main screen, the first an output of no screen,
/// when none has its identifier.
pub fn output_of(screen: u16, screens: &[Screen], outputs: &BTreeSet<u16>) -> Option<u16> {
    if outputs.contains(&screen) {
        return Some(screen);
    }
    let main = screens.first().is_some_and(|s| s.id == screen);
    let unmatched = |o: &&u16| !screens.iter().any(|s| s.id == **o);
    outputs.iter().find(unmatched).copied().filter(|_| main)
}

/// What tells a sender `screens`, on a link of `negotiated` features: all
/// of them where it takes `Screens`, the main one's size where it takes only
/// `ScreenSize`, nothing else.
pub fn announcement(screens: &[Screen], negotiated: u32) -> Option<vitral_proto::Message> {
    use vitral_proto::{caps, Message};
    let main = screens.first()?;
    if negotiated & caps::SCREENS != 0 {
        Some(Message::Screens {
            screens: screens.to_vec(),
        })
    } else if negotiated & caps::SCREEN_SIZE != 0 {
        Some(Message::ScreenSize {
            width: main.width,
            height: main.height,
        })
    } else {
        None
    }
}

/// Where `--snapshot PATH` writes the picture of `output` when there are
/// several screens: `PATH` with `-OUTPUT` before its extension.
pub fn snapshot_path(path: &Path, output: u16) -> PathBuf {
    let stem = path
        .file_stem()
        .map_or_else(Default::default, |s| s.to_string_lossy());
    let name = match path.extension() {
        Some(ext) => format!("{stem}-{output}.{}", ext.to_string_lossy()),
        None => format!("{stem}-{output}"),
    };
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(width: u32, x: i32, primary: bool) -> Monitor {
        Monitor {
            width,
            height: 1080,
            scale: 1.0,
            x,
            y: 0,
            primary,
        }
    }

    #[test]
    fn monitors_are_screens_the_primary_first() {
        let screens = of_monitors(&[
            monitor(1280, 1920, false),
            Monitor {
                scale: 1.5,
                ..monitor(1920, 0, true)
            },
            monitor(800, -800, false),
            monitor(0, 4000, false),
        ]);
        let described: Vec<_> = screens
            .iter()
            .map(|(i, s)| (*i, s.id, s.width, s.scale, s.x))
            .collect();
        assert_eq!(
            described,
            [
                (1, 0, 1920, 150, 0),
                (2, 1, 800, 100, -800),
                (0, 2, 1280, 100, 1920)
            ]
        );
        let many: Vec<_> = (0..20).map(|i| monitor(640, i * 640, false)).collect();
        assert_eq!(of_monitors(&many).len(), MAX_SCREENS);
        assert_eq!(scale_percent(f64::NAN), 100);
        assert_eq!(scale_percent(9.0), 400);
    }

    #[test]
    fn screens_are_given_on_the_command_line() {
        let screens = parse("1280x720,1024x768@200%,640x480+-640+100").unwrap();
        let described: Vec<_> = screens
            .iter()
            .map(|s| (s.id, s.width, s.height, s.scale, s.x, s.y))
            .collect();
        assert_eq!(
            described,
            [
                (0, 1280, 720, 100, 0, 0),
                (1, 1024, 768, 200, 1280, 0),
                (2, 640, 480, 100, -640, 100)
            ]
        );
        assert!(parse("1280").is_err());
        assert!(parse("0x720").is_err());
        assert!(parse("1280x720@10%").is_err());
        assert!(parse("1280x720+5").is_err());
    }

    #[test]
    fn each_screen_shows_its_output_and_the_main_one_any_other() {
        let screens = parse("800x600,800x600").unwrap();
        let outputs = |o: &[u16]| o.iter().copied().collect::<BTreeSet<u16>>();
        assert_eq!(output_of(0, &screens, &outputs(&[0, 1])), Some(0));
        assert_eq!(output_of(1, &screens, &outputs(&[0, 1])), Some(1));
        // A sender of one screen, which names its output as it likes.
        assert_eq!(output_of(0, &screens, &outputs(&[7])), Some(7));
        assert_eq!(output_of(1, &screens, &outputs(&[7])), None);
        assert_eq!(output_of(1, &screens, &outputs(&[0])), None);
    }

    #[test]
    fn older_senders_are_told_the_main_screen() {
        use vitral_proto::{caps, Message};
        let screens = parse("800x600,1024x768").unwrap();
        let all = announcement(&screens, caps::SCREENS | caps::SCREEN_SIZE);
        assert_eq!(
            all,
            Some(Message::Screens {
                screens: screens.clone()
            })
        );
        let main = announcement(&screens, caps::SCREEN_SIZE);
        let size = Message::ScreenSize {
            width: 800,
            height: 600,
        };
        assert_eq!(main, Some(size));
        assert_eq!(announcement(&screens, caps::LZ4), None);
        assert_eq!(announcement(&[], caps::SCREENS), None);
    }

    #[test]
    fn snapshots_of_several_screens_are_named_by_output() {
        assert_eq!(
            snapshot_path(Path::new("/tmp/seen.ppm"), 1),
            PathBuf::from("/tmp/seen-1.ppm")
        );
        assert_eq!(snapshot_path(Path::new("seen"), 0), PathBuf::from("seen-0"));
    }
}
