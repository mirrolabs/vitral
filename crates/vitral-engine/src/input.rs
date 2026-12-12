// SPDX-License-Identifier: AGPL-3.0-only
//! Messages from the receiver: input and requests, checked before the
//! sender acts on them. The keys, buttons, fingers and pen the receiver
//! holds are tracked so they can be released when the link ends.

use vitral_proto::{caps, window_request, Message};

use crate::{Engine, EngineError};

mod gate;
pub use gate::InputGate;
#[cfg(test)]
pub(crate) use gate::{MAX_HELD, MAX_TOUCHING};

impl Engine {
    /// Checks a receiver's `ScreenSize`: allowed once the feature was
    /// negotiated.
    pub fn check_screen_size(&self) -> Result<(), EngineError> {
        if self.connected()? & caps::SCREEN_SIZE == 0 {
            return Err(EngineError::UnexpectedMessage("screen-size"));
        }
        Ok(())
    }

    /// Checks a receiver's `DisplayRate`: allowed once the feature was
    /// negotiated.
    pub fn check_display_rate(&self) -> Result<(), EngineError> {
        if self.connected()? & caps::DISPLAY_RATE == 0 {
            return Err(EngineError::UnexpectedMessage("display-rate"));
        }
        Ok(())
    }

    /// Checks a receiver's `WindowRequest` or `ScreenRequest`: allowed once
    /// the window list was negotiated. The sender checks what the request
    /// asks for against its own list.
    ///
    /// Where the list comes only after a login
    /// (`caps::more::WINDOWS_AFTER_LOGIN`), a `WindowRequest` asking for the
    /// list is allowed, and nothing else: the receiver says its user wants
    /// the windows.
    pub fn check_windows(&self, msg: &Message) -> Result<(), EngineError> {
        self.connected()?;
        let more = self.negotiated_more();
        if more & caps::more::WINDOWS != 0 {
            return Ok(());
        }
        let asks_list = matches!(
            msg,
            Message::WindowRequest {
                action: window_request::LIST,
                ..
            }
        );
        if more & caps::more::WINDOWS_AFTER_LOGIN != 0 && asks_list {
            return Ok(());
        }
        Err(EngineError::UnexpectedMessage(msg.kind()))
    }

    /// Checks a receiver's `Screens`: allowed once the feature was
    /// negotiated.
    pub fn check_screens(&self) -> Result<(), EngineError> {
        if self.connected()? & caps::SCREENS == 0 {
            return Err(EngineError::UnexpectedMessage("screens"));
        }
        Ok(())
    }

    /// Checks an input message from the receiver before the sender acts on
    /// it.
    ///
    /// The message must be input whose feature was negotiated, refer to a
    /// known output, and carry key and button codes that are input event
    /// codes. Keys and buttons held down, fingers touching and the pen in
    /// range are tracked for [`Engine::release_held`].
    pub fn check_input(&mut self, msg: &Message) -> Result<(), EngineError> {
        self.gate.check(msg)
    }

    /// The gate this engine checks input through, for a thread that checks
    /// input as it comes off the link, apart from the engine's
    /// ([`InputGate`]). Input it passes is tracked here as
    /// [`Engine::check_input`] tracks it.
    pub fn input_gate(&self) -> InputGate {
        self.gate.clone()
    }

    /// The input that releases everything the receiver still holds, to
    /// deliver when its link ends: a release for every key and button held
    /// down, a cancel for every finger touching, the pen out of range, and
    /// the end of a finger's scrolling.
    ///
    /// Without these, a key held when the receiver disconnected would stay
    /// pressed, and repeat, on the sender, and a pen would keep drawing.
    pub fn release_held(&mut self) -> Vec<Message> {
        self.gate.release_held()
    }
}

#[cfg(test)]
mod tests;
