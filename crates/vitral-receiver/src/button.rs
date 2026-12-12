// SPDX-License-Identifier: AGPL-3.0-only
//! The speaker button of the window: where the computer's sound is, and the
//! one control the window draws over the picture, in its top right corner.
//! As on the browser receiver's page (`www/sound.js`):
//!
//! - Elsewhere, or nowhere: a grey speaker; a click brings the sound here,
//!   and the device that had it stops at once.
//! - Here: a white speaker with its waves; a click mutes it here.
//! - Here, muted: a speaker crossed out; a click plays it again.
//! - Switched off for this device by the computer's user: no button.
//!
//! The window's title says the same in words ([`Owner::title`]). A click on the button is
//! never sent to the computer. The button shows while the pointer moves
//! over the window, and for a while after the sound moves.

use std::time::{Duration, Instant};

use vitral_proto::audio_owner;

/// How long the button stays after the pointer last moved, or the sound
/// last moved.
pub const SHOWN_FOR: Duration = Duration::from_secs(3);
/// The icon's grid, in cells a side.
const GRID: u32 = 12;
/// The button's side and margin, in logical pixels.
const SIDE: f64 = 36.0;
const MARGIN: f64 = 12.0;

const BACKGROUND: u32 = 0x00_10_10_10;
const BORDER: u32 = 0x00_60_60_60;
const BRIGHT: u32 = 0x00_ff_ff_ff;
const DIM: u32 = 0x00_9a_9a_9a;

/// The speaker, then its waves, then the cross of a muted one.
const SPEAKER: [&str; 12] = [
    "....#.......",
    "...##.......",
    "..###.......",
    "#####.......",
    "#####.......",
    "#####.......",
    "#####.......",
    "#####.......",
    "#####.......",
    "..###.......",
    "...##.......",
    "....#.......",
];
const WAVES: [&str; 12] = [
    "............",
    ".........#..",
    "..........#.",
    ".......#...#",
    "........#..#",
    "........#..#",
    "........#..#",
    "........#..#",
    ".......#...#",
    "..........#.",
    ".........#..",
    "............",
];
const CROSS: [&str; 12] = [
    "............",
    "............",
    "............",
    "............",
    ".......#...#",
    "........#.#.",
    ".........#..",
    "........#.#.",
    ".......#...#",
    "............",
    "............",
    "............",
];

/// Where the sound is, as the sender last said, and since when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner {
    pub state: u8,
    /// The device it is on, when elsewhere; empty for none.
    pub name: String,
}

impl Owner {
    /// Whether a click asks for the sound (true) or mutes it (false); `None`
    /// where the button does nothing.
    pub fn click(&self) -> Option<bool> {
        match self.state {
            audio_owner::HERE => Some(false),
            audio_owner::MUTED | audio_owner::ELSEWHERE => Some(true),
            _ => None,
        }
    }

    /// Where the sound is, in words, for the window's title; `None` where
    /// it is never here.
    pub fn title(&self) -> Option<String> {
        match self.state {
            audio_owner::HERE => Some("Sound here".into()),
            audio_owner::MUTED => Some("Muted".into()),
            audio_owner::ELSEWHERE if !self.name.is_empty() => {
                Some(format!("Sound on {}", self.name))
            }
            audio_owner::ELSEWHERE => Some("Sound: the speaker plays it here".into()),
            _ => None,
        }
    }
}

/// The button's square in a window of `width` pixels, at `scale` pixels
/// per logical pixel: x, y and side.
pub fn area(width: u32, scale: f64) -> (u32, u32, u32) {
    let scale = if scale.is_finite() {
        scale.clamp(0.5, 8.0)
    } else {
        1.0
    };
    // A whole number of pixels per cell, so the icon stays crisp.
    let cell = ((SIDE * scale) / f64::from(GRID + 6)).round().max(1.0) as u32;
    let side = cell * (GRID + 6);
    let margin = (MARGIN * scale).round() as u32;
    let x = width.saturating_sub(side + margin);
    (x, margin, side)
}

/// True if the window position (`x`, `y`) is on the button.
pub fn hit((x, y): (f64, f64), width: u32, scale: f64) -> bool {
    let (bx, by, side) = area(width, scale);
    let (bx, by, side) = (f64::from(bx), f64::from(by), f64::from(side));
    x >= bx && y >= by && x < bx + side && y < by + side
}

/// Draws the button for `owner` into `target`, a window of `size`.
pub fn draw(target: &mut [u32], size: (u32, u32), scale: f64, owner: &Owner) {
    let (bx, by, side) = area(size.0, scale);
    if bx + side > size.0 || by + side > size.1 {
        return;
    }
    let cell = side / (GRID + 6);
    let width = size.0 as usize;
    let mut put = |x: u32, y: u32, colour: u32| {
        if let Some(p) = target.get_mut(y as usize * width + x as usize) {
            *p = colour;
        }
    };
    for y in by..by + side {
        for x in bx..bx + side {
            let edge = x == bx || y == by || x == bx + side - 1 || y == by + side - 1;
            put(x, y, if edge { BORDER } else { BACKGROUND });
        }
    }
    let (colour, extra) = match owner.state {
        audio_owner::HERE => (BRIGHT, Some(&WAVES)),
        audio_owner::MUTED => (BRIGHT, Some(&CROSS)),
        _ => (DIM, None),
    };
    let (ox, oy) = (bx + 3 * cell, by + 3 * cell);
    for icon in std::iter::once(&SPEAKER).chain(extra) {
        for (row, line) in icon.iter().enumerate() {
            for (col, c) in line.bytes().enumerate() {
                if c != b'#' {
                    continue;
                }
                let (cx, cy) = (ox + col as u32 * cell, oy + row as u32 * cell);
                for y in cy..cy + cell {
                    for x in cx..cx + cell {
                        put(x, y, colour);
                    }
                }
            }
        }
    }
}

/// When the button shows: for a while after the pointer moved over the
/// window or the sound moved, and while the pointer is on it.
#[derive(Debug, Default)]
pub struct Shown {
    until: Option<Instant>,
    pub over: bool,
}

impl Shown {
    /// Shows it for [`SHOWN_FOR`] from `now`.
    pub fn poke(&mut self, now: Instant) {
        self.until = Some(now + SHOWN_FOR);
    }

    pub fn visible(&self, now: Instant) -> bool {
        self.over || self.until.is_some_and(|u| now < u)
    }

    /// When it is to hide, if it shows.
    pub fn hides_at(&self) -> Option<Instant> {
        self.until.filter(|_| !self.over)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_asks_for_the_sound_or_mutes_it() {
        let owner = |state| Owner {
            state,
            name: "tablet".into(),
        };
        assert_eq!(owner(audio_owner::ELSEWHERE).click(), Some(true));
        assert_eq!(owner(audio_owner::HERE).click(), Some(false));
        assert_eq!(owner(audio_owner::MUTED).click(), Some(true));
        assert_eq!(owner(audio_owner::OFF).click(), None);
        let title = |state| owner(state).title();
        assert_eq!(title(audio_owner::ELSEWHERE).unwrap(), "Sound on tablet");
        assert_eq!(title(audio_owner::HERE).unwrap(), "Sound here");
        assert_eq!(title(audio_owner::OFF), None);
    }

    #[test]
    fn the_button_sits_top_right_and_is_drawn_there() {
        // 36 logical pixels at scale 1: 2 pixels a cell, 12 from the edges.
        assert_eq!(area(800, 1.0), (800 - 36 - 12, 12, 36));
        assert_eq!(area(800, 2.0), (800 - 72 - 24, 24, 72));
        assert!(hit((780.0, 20.0), 800, 1.0));
        assert!(!hit((700.0, 20.0), 800, 1.0));
        assert!(!hit((780.0, 60.0), 800, 1.0));
        let mut target = vec![0u32; 800 * 100];
        let here = Owner {
            state: audio_owner::HERE,
            name: String::new(),
        };
        draw(&mut target, (800, 100), 1.0, &here);
        let at = |x: usize, y: usize| target[y * 800 + x];
        assert_eq!(at(752, 12), BORDER);
        assert_eq!(at(753, 13), BACKGROUND);
        // The speaker's body, 3 cells in, and a wave.
        assert_eq!(at(752 + 6, 12 + 6 + 2 * 4), BRIGHT);
        assert_eq!(at(752 + 6 + 2 * 11, 12 + 6 + 2 * 5), BRIGHT);
        assert_eq!(at(10, 10), 0);
        // A window too small for it draws nothing.
        let mut tiny = vec![0u32; 20 * 20];
        draw(&mut tiny, (20, 20), 1.0, &here);
        assert!(tiny.iter().all(|&p| p == 0));
    }

    #[test]
    fn it_shows_after_motion_and_while_over_it() {
        let now = Instant::now();
        let mut shown = Shown::default();
        assert!(!shown.visible(now));
        shown.poke(now);
        assert!(shown.visible(now + Duration::from_secs(2)));
        assert!(!shown.visible(now + SHOWN_FOR));
        shown.over = true;
        assert!(shown.visible(now + SHOWN_FOR * 2));
        assert_eq!(shown.hides_at(), None);
    }
}
