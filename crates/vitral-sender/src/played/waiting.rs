// SPDX-License-Identifier: AGPL-3.0-only
//! The input that waits for the input thread ([`Waiting`]): merged as it is
//! queued, and bounded.
//!
//! A pointer motion takes the place of the motion that waits before it, and
//! a finger's move the place of that finger's move that waits before it, as
//! long as nothing came between them that must stay after the earlier one:
//! anything but fingers' messages and pointer motions for a motion; for a
//! finger's move, anything but other fingers' moves, touches and lifts, and
//! pointer motions. A finger's touch and lift are never merged or dropped,
//! and each finger's events keep their order. The desktop dates each event
//! when it gets it, and moves that reach it together would seem to come at
//! once, which programs take for a jump in speed when they compute a fling.
//!
//! Merging takes a lookup and a store, whatever waits. What cannot be merged
//! waits up to [`MAX_WAITING`] messages; input beyond is refused
//! ([`Refused::Full`]), as the engine refuses a receiver that holds too many
//! keys, and the link that sent it ends. What lets go of something held (a
//! key or button released, a finger lifted, a pen out of range, the end of
//! a finger's scrolling) still has [`RELEASE_ROOM`] more, so that a link that
//! ends can release what it held while others fill the queue.

use std::collections::{HashMap, VecDeque};
use std::fmt;

use vitral_proto::{finger_scroll, pen, touch, Message};

use crate::incoming::Heard;
use crate::touch_log::TouchLog;

/// The most input messages that wait for the desktop, merged moves aside:
/// a second of the desktop's slowest answers.
pub const MAX_WAITING: usize = 1024;
/// How many more releases may wait beyond [`MAX_WAITING`].
pub const RELEASE_ROOM: usize = 256;

/// Why input was not queued.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The input thread stopped.
    Stopped,
    /// [`MAX_WAITING`] messages wait already: the link that sent it ends.
    Full,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Stopped => "input has stopped",
            Self::Full => "too much input waits for the desktop",
        })
    }
}

impl std::error::Error for Refused {}

/// What waits for the input thread, and the log of the fingers.
#[derive(Default)]
pub(super) struct Waiting {
    queue: VecDeque<Heard>,
    /// How many messages left the queue: the place of its first one.
    first: u64,
    /// The place of the motion that a later motion takes the place of.
    motion: Option<u64>,
    /// The place of each finger's move that its later move takes the place
    /// of, by the receiver's id; each is a move that waits.
    moves: HashMap<u32, u64>,
    pub log: TouchLog,
    /// Whether input is still taken; false once the thread is to stop.
    pub open: bool,
}

impl Waiting {
    pub fn new() -> Self {
        Self {
            open: true,
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Queues `heard`, or merges it into what waits.
    pub fn push(&mut self, heard: Heard) -> Result<(), Refused> {
        if !self.open {
            return Err(Refused::Stopped);
        }
        let msg = &heard.1;
        let earlier = match *msg {
            Message::PointerMotion { .. } => self.motion,
            Message::Touch {
                id,
                phase: touch::MOVE,
                ..
            } => self.moves.get(&id).copied(),
            _ => None,
        };
        let room = if lets_go(msg) {
            MAX_WAITING + RELEASE_ROOM
        } else {
            MAX_WAITING
        };
        if earlier.is_none() && self.queue.len() >= room {
            return Err(Refused::Full);
        }
        if let Message::Touch { id, phase, .. } = *msg {
            self.log.heard(id, phase, heard.0);
        }
        let first = self.first;
        let place = earlier
            .and_then(|at| at.checked_sub(first))
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| self.queue.get_mut(i));
        if let Some(place) = place {
            if matches!(msg, Message::Touch { .. }) {
                self.log.merged(1);
            }
            *place = heard;
            return Ok(());
        }
        let at = first + self.queue.len() as u64;
        self.note(msg, at);
        self.queue.push_back(heard);
        Ok(())
    }

    /// Takes `msg`, queued at `at`, into account for what may merge later.
    fn note(&mut self, msg: &Message, at: u64) {
        match *msg {
            Message::PointerMotion { .. } => self.motion = Some(at),
            Message::Touch {
                id,
                phase: touch::MOVE,
                ..
            } => {
                self.moves.insert(id, at);
            }
            Message::Touch {
                phase: touch::CANCEL,
                ..
            } => self.moves.clear(),
            Message::Touch { id, .. } => {
                self.moves.remove(&id);
            }
            _ => {
                self.motion = None;
                self.moves.clear();
            }
        }
    }

    /// The message that waited longest.
    pub fn pop(&mut self) -> Option<Heard> {
        let heard = self.queue.pop_front()?;
        let at = self.first;
        self.first += 1;
        match heard.1 {
            Message::PointerMotion { .. } if self.motion == Some(at) => self.motion = None,
            Message::Touch {
                id,
                phase: touch::MOVE,
                ..
            } if self.moves.get(&id) == Some(&at) => {
                self.moves.remove(&id);
            }
            _ => {}
        }
        Some(heard)
    }
}

/// Whether `msg` lets go of something the receiver held.
fn lets_go(msg: &Message) -> bool {
    matches!(
        *msg,
        Message::Key { pressed: false, .. }
            | Message::PointerButton { pressed: false, .. }
            | Message::Touch {
                phase: touch::UP | touch::CANCEL,
                ..
            }
            | Message::Pen {
                phase: pen::OUT,
                ..
            }
            | Message::FingerScroll {
                phase: finger_scroll::END,
                ..
            }
    )
}

#[cfg(test)]
mod tests;
