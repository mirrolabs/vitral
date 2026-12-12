// SPDX-License-Identifier: AGPL-3.0-only
//! A tablet's pen, sent as it is (`Pen`) to a computer that takes it
//! (`caps::more::PEN`, Windows): its programs get the pen's pressure, tilt,
//! rotation, barrel button and eraser. Pointer events become the pen's
//! phases here; the page reads them from the browser (`crate::page`).
//!
//! By default ([`Mode::Auto`]) a pointer the browser says is a pen goes as
//! a pen, and every other as before. [`Mode::On`] sends one finger as the
//! pen too, for a stylus the browser takes for a finger; [`Mode::Off`]
//! leaves a pen as before, a mouse or a finger. While a pen touches, or
//! has just been near, fingers are a palm resting on the screen: they are
//! ignored.

use vitral_proto::{pen, Message};

/// How long after a pen was last heard of a finger is still taken for the
/// palm that holds it.
pub const PALM_MS: f64 = 500.0;
/// The pressure of a finger that touches, sent as a pen, where the
/// browser does not measure it.
const UNMEASURED: f32 = 0.5;
/// `buttons` of a pointer event: the tip (or a finger) touches, the barrel
/// button is held, the eraser touches.
const TIP: u16 = 1;
const BARREL: u16 = 2;
const ERASER: u16 = 32;

/// What the user asked of a pen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// A pen goes as a pen; nothing else does.
    #[default]
    Auto,
    /// A pen, and one finger, go as a pen.
    On,
    /// Nothing goes as a pen.
    Off,
}

impl Mode {
    /// The mode named "auto", "on" or "off"; true is "on", false "off".
    pub fn named(name: Option<&str>, on: Option<bool>) -> Option<Mode> {
        match (name, on) {
            (Some("auto"), _) => Some(Mode::Auto),
            (Some("on"), _) | (None, Some(true)) => Some(Mode::On),
            (Some("off"), _) | (None, Some(false)) => Some(Mode::Off),
            _ => None,
        }
    }

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Mode::Auto => "auto",
            Mode::On => "on",
            Mode::Off => "off",
        }
    }
}

/// What a pointer is, as the browser says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Pen,
    Finger,
    Mouse,
}

impl Kind {
    /// The kind of a `pointerType`.
    pub fn of(pointer_type: &str) -> Kind {
        match pointer_type {
            "pen" => Kind::Pen,
            "touch" => Kind::Finger,
            _ => Kind::Mouse,
        }
    }
}

/// What happened to a pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Happened {
    Down,
    Moved,
    Up,
    /// It left the picture, went out of range, or the browser took it.
    Gone,
}

/// One pointer event, as far as a pen is concerned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    pub happened: Happened,
    pub kind: Kind,
    pub id: i32,
    /// Where on the output, if over the picture or near it.
    pub at: Option<(i32, i32)>,
    pub buttons: u16,
    /// 0 to 1.
    pub pressure: f32,
    pub tilt_x: i32,
    pub tilt_y: i32,
    pub twist: i32,
}

/// What the page does with a pointer event.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    /// The event is the pen's, or a palm's: nothing else handles it.
    pub handled: bool,
    /// What goes to the computer, if anything.
    pub send: Vec<Message>,
    /// The pen came to touch: fingers that touch are a palm, taken back.
    pub palm: bool,
}

/// Where the pen is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum State {
    #[default]
    Away,
    Near,
    Touching,
}

/// The pen, as the page follows it.
#[derive(Debug, Default)]
pub struct Pens {
    mode: Mode,
    /// The computer takes a pen.
    taken: bool,
    /// A pen was seen since the page started.
    seen: bool,
    state: State,
    /// The pointer that is the pen while it is near, and what it was.
    id: Option<(i32, Kind)>,
    last: Option<(i32, i32)>,
    /// When a pen was last heard of, in ms.
    heard: Option<f64>,
}

impl Pens {
    /// A new session: the computer takes a pen or not; no pen is near.
    pub fn connected(&mut self, taken: bool) {
        self.taken = taken;
        self.state = State::Away;
        (self.id, self.last, self.heard) = (None, None, None);
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn taken(&self) -> bool {
        self.taken
    }

    pub fn seen(&self) -> bool {
        self.seen
    }

    /// Notes that a pen was used on the page; true the first time.
    pub fn saw(&mut self) -> bool {
        !std::mem::replace(&mut self.seen, true)
    }

    /// True if a pointer of `kind` may be the pen's, or a palm's, at `now`
    /// ms: what [`Pens::read`] is worth asking. A mouse never is.
    pub fn wants(&self, kind: Kind, now: f64) -> bool {
        self.taken
            && match (self.mode, kind) {
                (Mode::Off, _) | (_, Kind::Mouse) => false,
                (_, Kind::Pen) | (Mode::On, Kind::Finger) => true,
                (Mode::Auto, Kind::Finger) => self.palm(now),
            }
    }

    /// Sets the mode; a pen near goes away first, on `output`.
    pub fn set_mode(&mut self, mode: Mode, output: u16) -> Vec<Message> {
        let gone = self.away(output);
        self.mode = mode;
        gone
    }

    /// The pen goes away, as when the page loses focus: what goes to the
    /// computer, on `output`.
    pub fn away(&mut self, output: u16) -> Vec<Message> {
        let phases: &[u8] = match self.state {
            State::Away => &[],
            State::Near => &[pen::OUT],
            State::Touching => &[pen::UP, pen::OUT],
        };
        let (x, y) = self.last.unwrap_or((0, 0));
        let send = phases
            .iter()
            .map(|&phase| message(output, phase, (x, y), 0, (0, 0, 0), 0))
            .collect();
        self.state = State::Away;
        self.id = None;
        send
    }

    /// What `r`, on `output` at `now` ms, does as a pen.
    pub fn read(&mut self, r: &Reading, output: u16, now: f64) -> Outcome {
        if r.kind == Kind::Pen {
            self.seen = true;
        }
        if !self.taken || self.mode == Mode::Off {
            return Outcome::default();
        }
        let holder = self.id.filter(|&(id, _)| id != r.id).map(|(_, kind)| kind);
        if r.kind == Kind::Finger && (holder == Some(Kind::Finger) || self.palm(now)) {
            // A palm, or a second finger while one is the pen.
            return Outcome {
                handled: true,
                ..Outcome::default()
            };
        }
        let pens = match self.mode {
            Mode::On => r.kind != Kind::Mouse,
            _ => r.kind == Kind::Pen,
        };
        if !pens {
            return Outcome::default();
        }
        // Another pointer was the pen: this pen takes over from it.
        let mut out = Outcome {
            handled: true,
            send: if holder.is_some() {
                self.away(output)
            } else {
                Vec::new()
            },
            palm: false,
        };
        if r.kind == Kind::Pen {
            self.heard = Some(now);
        }
        let touching = r.buttons & (TIP | ERASER) != 0 && r.happened != Happened::Up;
        let gone = r.happened == Happened::Gone
            || (r.at.is_none() && !touching)
            || (r.happened == Happened::Up && r.kind == Kind::Finger);
        if gone {
            // A finger has no hover: it lifts and goes at once.
            if r.happened == Happened::Up {
                self.last = r.at.or(self.last);
            }
            out.send.extend(self.away(output));
            return out;
        }
        let Some(at) = r.at.or(self.last) else {
            return out;
        };
        let phase = match (self.state, touching) {
            (State::Touching, true) => pen::MOVE,
            (_, true) => pen::DOWN,
            (State::Touching, false) => pen::UP,
            (_, false) => pen::HOVER,
        };
        out.palm = phase == pen::DOWN && r.kind == Kind::Pen;
        let pressure = if touching {
            // A pen's own pressure, even 0 as its tip lands.
            let p = match r.kind {
                Kind::Finger if r.pressure <= 0.0 => UNMEASURED,
                _ => r.pressure,
            };
            (f64::from(p.clamp(0.0, 1.0)) * f64::from(pen::MAX_PRESSURE)).round() as u16
        } else {
            0
        };
        let mut buttons = 0;
        if r.buttons & BARREL != 0 {
            buttons |= pen::BARREL;
        }
        if r.buttons & ERASER != 0 {
            buttons |= pen::ERASER;
        }
        let how = (
            tilt(r.tilt_x),
            tilt(r.tilt_y),
            r.twist.rem_euclid(360) as u16,
        );
        out.send
            .push(message(output, phase, at, pressure, how, buttons));
        self.state = if touching {
            State::Touching
        } else {
            State::Near
        };
        self.id = Some((r.id, r.kind));
        self.last = Some(at);
        out
    }

    /// True while fingers are taken for a palm: a pen touches, or was
    /// heard of within [`PALM_MS`].
    fn palm(&self, now: f64) -> bool {
        let pen = self.id.is_some_and(|(_, kind)| kind == Kind::Pen);
        (pen && self.state == State::Touching) || self.heard.is_some_and(|t| now - t < PALM_MS)
    }
}

fn tilt(degrees: i32) -> i8 {
    degrees.clamp(-i32::from(pen::MAX_TILT), i32::from(pen::MAX_TILT)) as i8
}

/// A `Pen` message; `how` is its tilts and twist.
fn message(
    output: u16,
    phase: u8,
    (x, y): (i32, i32),
    pressure: u16,
    how: (i8, i8, u16),
    buttons: u8,
) -> Message {
    Message::Pen {
        output,
        phase,
        x,
        y,
        pressure,
        tilt_x: how.0,
        tilt_y: how.1,
        twist: how.2,
        buttons,
    }
}

#[cfg(test)]
mod tests;
