// SPDX-License-Identifier: AGPL-3.0-only
//! A receiver's fingers, as the frames of a touch screen: each frame holds
//! every finger touching, with what it does now, as Windows' touch
//! injection wants them. Fingers get identifiers of this program's own,
//! below [`MOST`], each the free one after the last given, so that a
//! contact that just lifted is not touched again at once; the receiver's
//! never reach the system. A frame is played on Windows ([`Screen`]);
//! elsewhere touch is not offered, and fingers do nothing. When frames are
//! played, and what the log says of them, is the [`Player`]'s.

mod player;
mod report;
#[cfg(test)]
mod tests;

use std::time::Instant;

#[cfg(test)]
use player::Clock;
pub use player::{Player, SystemClock, TouchTarget};

/// The most fingers at once.
pub const MOST: u32 = 10;
/// What Windows says (`GetLastError`) of a frame that came too close to the
/// one before: the same frame is to be played again.
pub const NOT_READY: u32 = 21;
/// What a frame gets where touch cannot be injected (`ERROR_NOT_SUPPORTED`).
const UNSUPPORTED: u32 = 50;

/// What a finger does in a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Down,
    /// Still touching, moved or not.
    Held,
    Up,
    Cancel,
}

/// A finger in a frame, at a pixel of the desktop, touching an area `size`
/// pixels across (0 when unknown).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Contact {
    pub id: u32,
    pub x: i32,
    pub y: i32,
    pub size: u32,
    pub phase: Phase,
}

/// A finger touching: the receiver's identifier and this program's, where
/// it touched and where it is, the farthest it went from there (in pixels,
/// for the log: a tap that went far is a drag to programs), when it
/// touched, the frames that held it, and whether one of them came after its
/// first ([`Phase::Held`]).
#[derive(Debug, Clone, Copy)]
struct Finger {
    theirs: u32,
    id: u32,
    start: (i32, i32),
    at: (i32, i32),
    farthest: u32,
    size: u32,
    down: Instant,
    frames: u32,
    updated: bool,
}

/// The fingers touching.
#[derive(Debug, Default)]
pub struct Fingers {
    touching: Vec<Finger>,
    /// The identifier given last.
    last: Option<u32>,
}

impl Fingers {
    /// Where the receiver's finger `theirs` is among those touching.
    fn find(&self, theirs: u32) -> Option<usize> {
        self.touching.iter().position(|f| f.theirs == theirs)
    }

    /// The receiver's finger `theirs` touches at `at`, `size` pixels
    /// across, at `now`: where it is among those touching, under the free
    /// identifier after the last given; `None` past [`MOST`].
    fn touch(&mut self, theirs: u32, at: (i32, i32), size: u32, now: Instant) -> Option<usize> {
        let after = self.last.map_or(0, |id| id + 1);
        let id = (0..MOST)
            .map(|n| (after + n) % MOST)
            .find(|id| self.touching.iter().all(|f| f.id != *id))?;
        self.last = Some(id);
        self.touching.push(Finger {
            theirs,
            id,
            start: at,
            at,
            farthest: 0,
            size,
            down: now,
            frames: 0,
            updated: false,
        });
        Some(self.touching.len() - 1)
    }

    /// The finger at `index` moved to `at`, `size` pixels across.
    fn moved(&mut self, index: usize, at: (i32, i32), size: u32) {
        if let Some(f) = self.touching.get_mut(index) {
            f.at = at;
            f.size = size;
            let went = f64::from(at.0.saturating_sub(f.start.0))
                .hypot(f64::from(at.1.saturating_sub(f.start.1)));
            // A distance on the desktop is far below u32::MAX.
            f.farthest = f.farthest.max(went.round() as u32);
        }
    }

    /// The frame in which the finger at `index` does `now`, and every other
    /// is still there.
    fn frame(&self, index: usize, now: Phase) -> Vec<Contact> {
        self.touching
            .iter()
            .enumerate()
            .map(|(i, f)| contact(f, if i == index { now } else { Phase::Held }))
            .collect()
    }

    /// The frame that says every finger is still there: Windows takes
    /// fingers that are not heard of for a while as gone.
    fn held(&self) -> Vec<Contact> {
        self.touching
            .iter()
            .map(|f| contact(f, Phase::Held))
            .collect()
    }

    /// `frame` was played: its fingers were held by one frame more, and
    /// those it said are still there were updated since they touched.
    fn played(&mut self, frame: &[Contact]) {
        for c in frame {
            if let Some(f) = self.touching.iter_mut().find(|f| f.id == c.id) {
                f.frames = f.frames.saturating_add(1);
                f.updated |= c.phase == Phase::Held;
            }
        }
    }

    /// Forgets the finger at `index`, which lifted or was taken away.
    fn remove(&mut self, index: usize) -> Option<Finger> {
        (index < self.touching.len()).then(|| self.touching.remove(index))
    }

    /// Forgets every finger: for when Windows refused a frame and the
    /// fingers it knows are not these. They are given back, with the frame
    /// that takes them away.
    fn take_all(&mut self) -> (Vec<Finger>, Vec<Contact>) {
        let gone = std::mem::take(&mut self.touching);
        let frame = gone.iter().map(|f| contact(f, Phase::Cancel)).collect();
        (gone, frame)
    }

    pub fn is_empty(&self) -> bool {
        self.touching.is_empty()
    }

    pub fn count(&self) -> usize {
        self.touching.len()
    }
}

fn contact(f: &Finger, phase: Phase) -> Contact {
    Contact {
        id: f.id,
        x: f.at.0,
        y: f.at.1,
        size: f.size,
        phase,
    }
}

/// Where frames are played: the desktop, as a touch screen.
pub struct Screen {
    #[cfg(windows)]
    touch: Option<vitral_win32::touch::Touch>,
}

impl Screen {
    /// Readies the desktop for touches, in the thread that plays them.
    pub fn new() -> Self {
        Self {
            #[cfg(windows)]
            touch: vitral_win32::touch::Touch::new(),
        }
    }

    /// True if this computer takes touches.
    pub fn available() -> bool {
        cfg!(windows)
    }
}

#[cfg(windows)]
impl TouchTarget for Screen {
    fn play_frame(&mut self, frame: &[Contact]) -> Result<(), u32> {
        use vitral_win32::touch::{Contact as Their, Phase as P};
        let Some(touch) = &self.touch else {
            return Err(UNSUPPORTED);
        };
        let frame: Vec<Their> = frame
            .iter()
            .map(|c| Their {
                id: c.id,
                x: c.x,
                y: c.y,
                size: c.size,
                phase: match c.phase {
                    Phase::Down => P::Down,
                    Phase::Held => P::Held,
                    Phase::Up => P::Up,
                    Phase::Cancel => P::Cancel,
                },
            })
            .collect();
        touch.inject(&frame)
    }

    fn reinit_touch(&mut self) -> bool {
        match &mut self.touch {
            Some(touch) => touch.reinitialize(),
            None => {
                self.touch = vitral_win32::touch::Touch::new();
                self.touch.is_some()
            }
        }
    }
}

#[cfg(not(windows))]
impl TouchTarget for Screen {
    fn play_frame(&mut self, _: &[Contact]) -> Result<(), u32> {
        Err(UNSUPPORTED)
    }

    fn reinit_touch(&mut self) -> bool {
        false
    }
}
