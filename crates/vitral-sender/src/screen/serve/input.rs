// SPDX-License-Identifier: AGPL-3.0-only
//! A receiver's input, passed to the desktop.

use std::time::Instant;

use vitral_proto::Message;

use super::{Connected, Latest};
use crate::played::{Feed, Refused};
use crate::Result;

/// Where the receivers' input goes: the desktop.
pub trait Input: Send {
    /// Passes one input message (pointer, button, wheel, key) on.
    fn deliver(&self, msg: Message) -> Result<()>;

    /// Passes on one input message that came off the link at `heard`, for
    /// a desktop that logs how long input takes to reach it.
    fn deliver_heard(&self, msg: Message, heard: Instant) -> Result<()> {
        let _ = heard;
        self.deliver(msg)
    }

    /// Where input may be queued from another thread, for a desktop that
    /// plays it in a thread of its own ([`crate::played`]): each
    /// receiver's input then goes there as soon as it comes off the link,
    /// checked as the screen's thread checks it
    /// ([`crate::ConnectedReceiver::play_at_once`]). `None` where input
    /// goes only from the screen's thread.
    fn feed(&self) -> Option<Feed> {
        None
    }
}

/// Passes the receiver's input to the desktop, but for what was already
/// played as it came off the link ([`super::welcome`]). A finger moving or
/// a wheel turning scrolls: what changes then stays exact, not video.
/// Where the pointer, finger or text cursor is, is where exact pixels go
/// first ([`super::pace`], [`super::focus`]). Input that finds no room
/// where the desktop's input waits ([`Refused::Full`]) ends the link.
pub(super) fn pass_input(
    c: &mut Connected,
    input: &impl Input,
    latest: &Latest,
    program: &str,
) -> Result<()> {
    let (pace, focus, asked) = (&mut c.pace, &mut c.focus, &mut c.listed.asked);
    let acted = &mut c.first.acted;
    let mut full = None;
    c.receiver.pass_input_heard(&mut |msg, heard, played| {
        // Answered by the screen, not the desktop's input ([`super::listing`]).
        if matches!(
            msg,
            vitral_proto::Message::WindowRequest { .. }
                | vitral_proto::Message::ScreenRequest { .. }
        ) {
            asked.push(msg);
            return;
        }
        *acted = true;
        latest.input(&msg);
        pace.input(&msg);
        focus.input(&msg, std::time::Instant::now());
        if played || full.is_some() {
            return;
        }
        match input.deliver_heard(msg, heard) {
            // As where it plays as it comes off the link: the link ends.
            Err(e) if e.downcast_ref::<Refused>() == Some(&Refused::Full) => full = Some(e),
            Err(e) => say!(program, "the desktop refused input: {e}"),
            Ok(()) => {}
        }
    })?;
    full.map_or(Ok(()), Err)
}
