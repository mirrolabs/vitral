// SPDX-License-Identifier: AGPL-3.0-only
//! A deterministic synthetic desktop: a background, a few windows with
//! text-like content, a video area and a cursor. Each [`Scenario`] animates
//! it the way a common desktop activity would.

use std::fmt;

/// A desktop activity to simulate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Scenario {
    /// Nothing changes except the cursor.
    Idle,
    /// A few characters appear in an editor every frame.
    Typing,
    /// A document scrolls by a fixed number of lines every frame.
    Scrolling,
    /// A window is dragged across the screen.
    Drag,
    /// A video plays inside a window.
    Video,
}

impl Scenario {
    pub const ALL: [Scenario; 5] = [
        Scenario::Idle,
        Scenario::Typing,
        Scenario::Scrolling,
        Scenario::Drag,
        Scenario::Video,
    ];
}

impl fmt::Display for Scenario {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Scenario::Idle => "idle",
            Scenario::Typing => "typing",
            Scenario::Scrolling => "scrolling",
            Scenario::Drag => "window drag",
            Scenario::Video => "video",
        };
        f.write_str(name)
    }
}

/// A window of the synthetic desktop.
pub struct Window {
    pub id: u32,
    pub x: i32,
    pub y: i32,
    pub z: i16,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
}

/// What changed during one [`Scene::step`], beyond window contents.
#[derive(Debug, Default, Clone, Copy)]
pub struct StepInfo {
    /// The document window scrolled its content up by this many pixels.
    pub scrolled_px: Option<u32>,
}

impl StepInfo {
    /// Combines the changes of a later step, for a sender that skipped
    /// producing a frame in between.
    pub fn merge(self, later: StepInfo) -> StepInfo {
        let scrolled_px = match (self.scrolled_px, later.scrolled_px) {
            (Some(a), Some(b)) => Some(a.saturating_add(b)),
            (a, b) => a.or(b),
        };
        StepInfo { scrolled_px }
    }
}

/// The synthetic desktop.
pub struct Scene {
    pub width: u32,
    pub height: u32,
    pub background: Vec<u32>,
    pub windows: Vec<Window>,
    pub cursor: (i32, i32),
    frame: u64,
    typed: u32,
    scroll_line: u32,
}

pub const BACKGROUND_ID: u32 = 1;
pub const EDITOR_ID: u32 = 10;
pub const DOCUMENT_ID: u32 = 11;
pub const VIDEO_ID: u32 = 12;

const TITLE_BAR: u32 = 28;
const LINE_HEIGHT: u32 = 18;
const GLYPH_WIDTH: u32 = 9;
const SCROLL_STEP: u32 = 2 * LINE_HEIGHT;

/// ARGB cursor picture used by every tool (12 x 19 arrow).
pub fn cursor_image() -> (u16, u16, Vec<u32>) {
    const ROWS: [&str; 19] = [
        "X...........",
        "XX..........",
        "XWX.........",
        "XWWX........",
        "XWWWX.......",
        "XWWWWX......",
        "XWWWWWX.....",
        "XWWWWWWX....",
        "XWWWWWWWX...",
        "XWWWWWWWWX..",
        "XWWWWWWWWWX.",
        "XWWWWWWXXXXX",
        "XWWWXWWX....",
        "XWWXXWWX....",
        "XWX..XWWX...",
        "XX...XWWX...",
        "X.....XWWX..",
        "......XWWX..",
        ".......XX...",
    ];
    let pixels = ROWS
        .iter()
        .flat_map(|r| {
            r.bytes().map(|b| match b {
                b'X' => 0xff00_0000,
                b'W' => 0xffff_ffff,
                _ => 0,
            })
        })
        .collect();
    (12, 19, pixels)
}

impl Scene {
    pub fn new(width: u32, height: u32) -> Self {
        let background = (0..height)
            .flat_map(|y| {
                (0..width).map(move |x| {
                    rgb(
                        20 + (x * 30 / width) as u8,
                        40 + (y * 50 / height) as u8,
                        70,
                    )
                })
            })
            .collect();
        let mut scene = Self {
            width,
            height,
            background,
            windows: Vec::new(),
            cursor: (width as i32 / 2, height as i32 / 2),
            frame: 0,
            typed: 0,
            scroll_line: 0,
        };
        let w = |f: f32| (width as f32 * f) as u32;
        let h = |f: f32| (height as f32 * f) as u32;
        scene.add_window(
            EDITOR_ID,
            w(0.05) as i32,
            h(0.08) as i32,
            1,
            w(0.42),
            h(0.55),
            rgb(250, 250, 250),
        );
        scene.add_window(
            DOCUMENT_ID,
            w(0.50) as i32,
            h(0.12) as i32,
            2,
            w(0.45),
            h(0.60),
            rgb(255, 255, 255),
        );
        scene.add_window(
            VIDEO_ID,
            w(0.12) as i32,
            h(0.58) as i32,
            3,
            w(0.34),
            w(0.34) * 9 / 16 + TITLE_BAR,
            rgb(0, 0, 0),
        );
        for line in 0..scene.window(EDITOR_ID).height / LINE_HEIGHT {
            scene.draw_text_line(EDITOR_ID, line, line * 7 + 3, 0x00_2b2b2b);
        }
        let doc_lines = scene.window(DOCUMENT_ID).height / LINE_HEIGHT;
        for line in 0..doc_lines {
            scene.draw_text_line(DOCUMENT_ID, line, line, 0x00_1a1a1a);
        }
        scene.scroll_line = doc_lines;
        scene.draw_video_frame();
        scene
    }

    pub fn window(&self, id: u32) -> &Window {
        self.windows
            .iter()
            .find(|w| w.id == id)
            .expect("known window")
    }

    fn window_mut(&mut self, id: u32) -> &mut Window {
        self.windows
            .iter_mut()
            .find(|w| w.id == id)
            .expect("known window")
    }

    /// Makes the video's window as large as the screen, over the other
    /// windows: a film played full screen, for tests of receivers.
    pub fn fill_with_video(&mut self) {
        let (width, height) = (self.width, self.height);
        let top = self.windows.iter().map(|w| w.z).max().unwrap_or(0);
        self.windows.retain(|w| w.id != VIDEO_ID);
        self.add_window(VIDEO_ID, 0, 0, top + 1, width, height, rgb(0, 0, 0));
    }

    #[allow(clippy::too_many_arguments)]
    fn add_window(&mut self, id: u32, x: i32, y: i32, z: i16, width: u32, height: u32, fill: u32) {
        let mut pixels = vec![fill; (width * height) as usize];
        for p in &mut pixels[..(TITLE_BAR * width) as usize] {
            *p = rgb(60, 63, 70);
        }
        self.windows.push(Window {
            id,
            x,
            y,
            z,
            width,
            height,
            pixels,
        });
    }

    /// Draws one line of text-like glyph blocks. `seed` selects the "words".
    fn draw_text_line(&mut self, id: u32, line: u32, seed: u32, color: u32) {
        let win = self.window_mut(id);
        let top = TITLE_BAR + 6 + line * LINE_HEIGHT;
        if top + LINE_HEIGHT > win.height {
            return;
        }
        let bg = win.pixels[(top * win.width + 2) as usize];
        let columns = (win.width - 24) / GLYPH_WIDTH;
        for row in top..top + LINE_HEIGHT {
            let start = (row * win.width) as usize;
            win.pixels[start + 2..start + win.width as usize - 2].fill(bg);
        }
        let length = 20 + hash(seed) % (columns.max(21) - 20);
        for col in 0..length.min(columns) {
            if hash(seed * 131 + col) % 6 == 0 {
                continue; // space between words
            }
            let shape = hash(seed ^ (col * 7919));
            for gy in 3..LINE_HEIGHT - 4 {
                for gx in 1..GLYPH_WIDTH - 1 {
                    if (shape >> ((gy * 3 + gx) % 31)) & 1 == 1 {
                        let px = 12 + col * GLYPH_WIDTH + gx;
                        win.pixels[((top + gy) * win.width + px) as usize] = color;
                    }
                }
            }
        }
    }

    fn draw_video_frame(&mut self) {
        let t = self.frame as u32;
        let win = self.window_mut(VIDEO_ID);
        for y in TITLE_BAR..win.height {
            for x in 0..win.width {
                let n = hash(x ^ (y << 12) ^ (t << 22)) & 0x0f;
                let r = ((x + t * 3) % 256) as u8;
                let g = ((y * 2 + t * 5) % 256) as u8;
                let b = ((x + y + t * 7) % 256) as u8;
                win.pixels[(y * win.width + x) as usize] = rgb(r ^ n as u8, g, b ^ (n as u8) << 1);
            }
        }
    }

    /// Advances the scene by one frame.
    pub fn step(&mut self, scenario: Scenario) -> StepInfo {
        self.frame += 1;
        let f = self.frame as i32;
        self.cursor = (
            self.width as i32 / 2 + (f * 7) % 200 - 100,
            self.height as i32 / 2 + (f * 3) % 120 - 60,
        );
        let mut info = StepInfo::default();
        match scenario {
            Scenario::Idle => {}
            Scenario::Typing => {
                self.typed += 1;
                let line = 4 + (self.typed / 40) % 12;
                self.draw_text_line(EDITOR_ID, line, 1000 + self.typed, 0x00_0b3d91);
            }
            Scenario::Scrolling => {
                let win = self.window_mut(DOCUMENT_ID);
                let (width, height) = (win.width, win.height);
                let body = TITLE_BAR..height;
                let src = ((body.start + SCROLL_STEP) * width) as usize..(height * width) as usize;
                win.pixels.copy_within(src, (body.start * width) as usize);
                let lines = (height - TITLE_BAR - 6) / LINE_HEIGHT;
                for k in 0..SCROLL_STEP / LINE_HEIGHT {
                    self.scroll_line += 1;
                    self.draw_text_line(
                        DOCUMENT_ID,
                        lines - SCROLL_STEP / LINE_HEIGHT + k,
                        self.scroll_line,
                        0x00_1a1a1a,
                    );
                }
                // Clear the strip below the last full line so it matches the copy.
                let win = self.window_mut(DOCUMENT_ID);
                let last = TITLE_BAR + 6 + lines * LINE_HEIGHT;
                for row in last..height {
                    let s = (row * width) as usize;
                    win.pixels[s + 2..s + width as usize - 2].fill(rgb(255, 255, 255));
                }
                info.scrolled_px = Some(SCROLL_STEP);
            }
            Scenario::Drag => {
                let (sw, sh) = (self.width as i32, self.height as i32);
                let win = self.window_mut(DOCUMENT_ID);
                win.x = (sw / 3) + ((f * 9) % (sw / 3));
                win.y = (sh / 10) + ((f * 4) % (sh / 5));
            }
            Scenario::Video => self.draw_video_frame(),
        }
        info
    }

    /// The flat picture a perfect receiver would show (without the cursor).
    pub fn compose(&self) -> Vec<u32> {
        let mut out = self.background.clone();
        let mut order: Vec<&Window> = self.windows.iter().collect();
        order.sort_by_key(|w| (w.z, w.id));
        for w in order {
            for row in 0..w.height as i32 {
                let ty = w.y + row;
                if ty < 0 || ty >= self.height as i32 {
                    continue;
                }
                let x0 = w.x.max(0);
                let x1 = (w.x + w.width as i32).min(self.width as i32);
                if x0 >= x1 {
                    continue;
                }
                let s = (row as u32 * w.width) as usize + (x0 - w.x) as usize;
                let t = (ty as u32 * self.width) as usize + x0 as usize;
                let n = (x1 - x0) as usize;
                out[t..t + n].copy_from_slice(&w.pixels[s..s + n]);
            }
        }
        out
    }
}

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

/// Small integer hash (deterministic content without a random crate).
fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}
