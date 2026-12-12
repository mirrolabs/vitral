// SPDX-License-Identifier: AGPL-3.0-only
//! A receiver with several screens, each a screen of its own (spec section
//! 5.19): its link split into one [`ConnectedReceiver`] a screen, so that
//! each is served as any receiver is ([`crate::screen::serve`]), by the
//! thread of its own screen.
//!
//! The parts share the link: its writer, each message written whole, its
//! rate ([`crate::rate::Shared`]), and one reader, whose messages a thread
//! routes to the part they are for: acknowledgements, checks, pointer
//! motions and fingers by their output, requests for key frames by their
//! layer, keys, buttons, the wheel and typed text to the part the pointer
//! last moved on, and everything else (the sound asked for, reports, the
//! screens announced again) to the main part, the first. Each part has an engine of its own, already greeted,
//! with the output of its screen's identifier and layers of its own; the
//! link's one cursor shows on the output the pointer is on. The main part
//! closes the link when it goes, so that the others go with it.

use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;

use vitral_engine::Engine;
use vitral_proto::{placement_order, Message, Screen};

use crate::at_once::Came;
use crate::{ConnectedReceiver, Result, Waker};

/// The layers of each part: part `k` numbers its own from `k * LAYERS`.
pub const LAYERS: u32 = 16;

/// Which part of its link a receiver is.
#[derive(Debug, Clone, Default)]
pub(crate) struct Part {
    /// Its place among the receiver's screens, from the main one
    /// rightwards ([`placement_order`]).
    pub place: usize,
    /// Its output, and the first of its layers.
    pub output: u16,
    pub layer_base: u32,
    /// The output that shows the link's cursor, on a link split in parts.
    cursor: Option<Arc<Mutex<Option<u16>>>>,
    /// Whether it closes the link when it goes: the main part of a split one.
    pub closes: bool,
}

impl Part {
    /// Whether a message of this part's engine goes on the link: of the
    /// cursor, only what the part that shows it sends.
    pub fn passes(&self, msg: &Message) -> bool {
        let Some(shown) = &self.cursor else {
            return true;
        };
        let Ok(mut shown) = shown.lock() else {
            return true;
        };
        let mine = shown.is_none_or(|o| o == self.output);
        match *msg {
            Message::CursorMove { visible: true, .. } => {
                *shown = Some(self.output);
                true
            }
            Message::CursorMove { visible: false, .. } => {
                if mine {
                    *shown = None;
                }
                mine
            }
            Message::CursorImage { .. } | Message::CursorDensity { .. } => mine,
            _ => true,
        }
    }
}

impl ConnectedReceiver {
    /// Its place among the receiver's screens: 0 for the main one, or a
    /// receiver of one screen.
    pub fn place(&self) -> usize {
        self.part.place
    }

    /// The output it is shown on.
    pub fn output(&self) -> u16 {
        self.part.output
    }

    /// The identifier of its layer `n` (1, 2…), apart from other parts'.
    pub fn layer(&self, n: u32) -> u32 {
        self.part.layer_base + n
    }

    /// Whether its leaving says the receiver left: false for the parts of a
    /// split link but the main one, which go with it.
    pub fn is_main(&self) -> bool {
        self.part.place == 0
    }

    /// Splits the link of a receiver that announced several screens into
    /// one receiver a screen, in placement order: this one first, shown on
    /// the main screen. A receiver of one screen, or none, stays whole.
    pub fn split(mut self) -> Result<Vec<ConnectedReceiver>> {
        let Some(screens) = self.screens.clone().filter(|s| s.len() > 1) else {
            return Ok(vec![self]);
        };
        let order = placement_order(&screens);
        let cursor = Arc::new(Mutex::new(None));
        let mut routes = Vec::new();
        let mut parts = Vec::new();
        let mut link = None;
        for (place, screen) in order.iter().enumerate() {
            // Bounded, as the link's own: a part that does not keep up
            // holds the others back rather than filling memory.
            let (to, from) = mpsc::sync_channel(1024);
            routes.push(Route {
                output: screen.id,
                to,
            });
            let part = Part {
                place,
                output: screen.id,
                layer_base: place as u32 * LAYERS,
                cursor: Some(Arc::clone(&cursor)),
                closes: place == 0,
            };
            if place == 0 {
                self.part = part;
                self.screen_size = Some((screen.width, screen.height));
                link = Some(std::mem::replace(&mut self.incoming, from));
                continue;
            }
            let mut engine = Engine::new(self.config);
            engine.accept_hello(&self.greeting)?;
            let mut other = ConnectedReceiver::new(
                engine,
                (self.name.clone(), self.device.clone()),
                self.writer.clone(),
                from,
                None,
                self.timed,
            );
            other.part = part;
            // One rate for the link, shared by its parts.
            other.pacing.rate = self.pacing.rate.another();
            other.screen_size = Some((screen.width, screen.height));
            other.display_rate = self.display_rate;
            (other.greeting, other.config, other.wake) =
                (self.greeting.clone(), self.config, Arc::clone(&self.wake));
            parts.push(other);
        }
        let (link, wake) = (link.ok_or("no main screen")?, Arc::clone(&self.wake));
        thread::Builder::new()
            .name("link-parts".into())
            .spawn(move || route(&link, &routes, &wake))?;
        Ok(std::iter::once(self).chain(parts).collect())
    }
}

/// Where the router sends what a part is to get.
struct Route {
    output: u16,
    to: mpsc::SyncSender<Came>,
}

/// The part a message of the receiver is for, out of parts of `outputs`
/// (the main one first); `typing` is the part the pointer last moved on,
/// which keys and buttons go to.
pub(crate) fn destination(msg: &Message, outputs: &[u16], typing: &mut usize) -> usize {
    let by_output = |output: u16| outputs.iter().position(|&o| o == output).unwrap_or(0);
    match *msg {
        Message::PointerMotion { output, .. }
        | Message::Touch { output, .. }
        | Message::FingerScroll { output, .. }
        | Message::Pen { output, .. } => {
            *typing = by_output(output);
            *typing
        }
        Message::Ack { output, .. } | Message::Check { output, .. } => by_output(output),
        Message::VideoKeyframeRequest { layer } => {
            let part = (layer / LAYERS) as usize;
            if part < outputs.len() {
                part
            } else {
                0
            }
        }
        Message::Key { .. }
        | Message::PointerButton { .. }
        | Message::PointerAxis { .. }
        | Message::Text { .. } => *typing,
        _ => 0,
    }
}

/// Routes what the receiver sends to its parts until the link closes, or
/// the main part goes; each part then finds its channel closed.
fn route(incoming: &mpsc::Receiver<Came>, routes: &[Route], wake: &Waker) {
    let outputs: Vec<u16> = routes.iter().map(|r| r.output).collect();
    let mut typing = 0;
    while let Ok(came) = incoming.recv() {
        let to = destination(&came.heard.1, &outputs, &mut typing);
        // A part that went gets nothing more; without the main one, the
        // link is over.
        if routes[to].to.send(came).is_err() && to == 0 {
            break;
        }
        wake();
    }
    wake();
}

/// The screens made for the parts of devices beyond their main one,
/// remembered by device and place, so that a device that comes back with
/// its screens gets the same ones.
pub struct Extra<M> {
    made: HashMap<(String, usize), M>,
}

impl<M> Default for Extra<M> {
    fn default() -> Self {
        Self {
            made: HashMap::new(),
        }
    }
}

impl<M> Extra<M> {
    /// The screen of the part of `device` at `place`
    /// ([`ConnectedReceiver::place`]): the one made for it before, or one
    /// `make` makes now.
    pub fn screen_for(
        &mut self,
        device: &str,
        place: usize,
        make: impl FnOnce() -> Result<M>,
    ) -> Result<&mut M> {
        let key = (device.to_owned(), place);
        if !self.made.contains_key(&key) {
            let made = make()?;
            self.made.insert(key.clone(), made);
        }
        self.made.get_mut(&key).ok_or_else(|| "no screen".into())
    }

    /// Every screen made, with its device.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &M)> {
        self.made
            .iter()
            .map(|((device, _), m)| (device.as_str(), m))
    }

    /// The screens made for `device`.
    pub fn of<'a>(&'a self, device: &'a str) -> impl Iterator<Item = &'a M> {
        self.iter()
            .filter(move |(d, _)| *d == device)
            .map(|(_, m)| m)
    }

    /// Every screen made for `device`, with its screen place (`1, 2, ...`).
    pub fn of_with_place<'a>(&'a self, device: &'a str) -> impl Iterator<Item = (usize, &'a M)> {
        self.made
            .iter()
            .filter(move |((d, _), _)| d == device)
            .map(|((_, place), m)| (*place, m))
    }

    /// Takes every screen made for `device`.
    pub fn remove_device(&mut self, device: &str) -> Vec<M> {
        let keys: Vec<(String, usize)> = self
            .made
            .keys()
            .filter(|(d, _)| d == device)
            .cloned()
            .collect();
        keys.into_iter()
            .filter_map(|k| self.made.remove(&k))
            .collect()
    }

    /// Takes every screen made.
    pub fn into_values(self) -> impl Iterator<Item = M> {
        self.made.into_values()
    }
}

/// Screens announced again: whether they differ from those a link began
/// with so that the link must start again for them. A screen of one that
/// takes another size is no reason; another count, or any change while a
/// link is split, is.
pub(crate) fn changed(known: &[Screen], announced: &[Screen]) -> bool {
    known.len() != announced.len() || (known.len() > 1 && known != announced)
}

#[cfg(test)]
mod tests;
