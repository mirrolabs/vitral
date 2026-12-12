// SPDX-License-Identifier: AGPL-3.0-only
//! The sending half of a link, shared by the thread that sends frames, the
//! one that sends the sound ([`crate::sound`]) and the cursor's moves.

use std::io;
use std::sync::{Arc, Mutex};

use vitral_proto::{caps, Message};
use vitral_transport::audio_lane::AudioLaneLink;
use vitral_transport::cursor_lane::{CursorDatagramLink, CursorSealer};
use vitral_transport::secure::SecureWriter;
use vitral_transport::MessageWriter;

use crate::sound::lane;

/// Unreliable cursor datagram channel shared across split outputs, and the
/// name of the program, for the log.
type CursorLane = Option<(Box<dyn CursorDatagramLink>, CursorSealer, String)>;

/// The sending half of a link, shared by the thread that sends frames and
/// the one that sends audio. Each message is written whole, under the
/// lock, so the two interleave only between messages. The audio lane and
/// cursor datagram channel each have a lock of their own so neither waits
/// behind frames.
#[derive(Clone)]
pub struct LinkWriter {
    main: Arc<Mutex<SecureWriter>>,
    lane: Arc<Mutex<lane::Lane>>,
    cursor: Arc<Mutex<CursorLane>>,
}

impl LinkWriter {
    /// Shares `writer`, the sending half of a secure link.
    pub fn new(writer: SecureWriter) -> Self {
        Self {
            main: Arc::new(Mutex::new(writer)),
            lane: Arc::default(),
            cursor: Arc::default(),
        }
    }

    /// Sends the sound's packets on the link's audio lane, `link`, if it
    /// has one and `negotiated` says the receiver reads it; `program` names
    /// the sender in the log.
    pub fn use_lane(&self, program: &str, link: Option<Box<dyn AudioLaneLink>>, negotiated: u32) {
        let mut lane = crate::lock(&self.lane);
        *lane = lane::Lane::new(program, link, negotiated);
    }

    /// Enables unreliable WebTransport datagrams for `CursorMove` when both
    /// peers negotiated `caps::CURSOR_DATAGRAMS`, announcing a fresh session
    /// key on the reliable stream first.
    pub fn use_cursor_lane(
        &self,
        program: &str,
        link: Option<Box<dyn CursorDatagramLink>>,
        negotiated: u32,
    ) -> io::Result<()> {
        if negotiated & caps::CURSOR_DATAGRAMS == 0 {
            return Ok(());
        }
        let Some(link) = link else {
            return Ok(());
        };
        let key = match vitral_transport::new_lane_key() {
            Ok(key) => key,
            Err(e) => {
                say!(program, "{}", no_cursor_lane(&e));
                return Ok(());
            }
        };
        {
            let mut main = self.locked()?;
            main.send(&Message::CursorLane { key })?;
            main.flush()?;
        }
        {
            let mut cursor = crate::lock(&self.cursor);
            *cursor = Some((link, CursorSealer::new(&key), program.to_owned()));
            say!(
                program,
                "cursor: pointer moves go over WebTransport datagrams"
            );
        }
        Ok(())
    }

    /// True when an active WebTransport datagram lane carries `CursorMove`.
    pub fn has_cursor_datagram(&self) -> bool {
        self.cursor.lock().is_ok_and(|guard| guard.is_some())
    }

    /// Sends a `CursorMove` as a datagram if the cursor lane is active.
    ///
    /// Returns the bytes sent, or `None` when the caller must use the reliable
    /// link: there is no lane, or it just failed and was dropped.
    pub fn send_cursor_datagram(&self, msg: &Message) -> Option<usize> {
        let Ok(mut guard) = self.cursor.lock() else {
            return None;
        };
        let (link, sealer, program) = guard.as_mut()?;
        match sealer
            .seal(msg)
            .and_then(|record| link.send_datagram(&record).map(|()| record.len()))
        {
            Ok(bytes) => Some(bytes),
            Err(e) => {
                say!(program, "{}", cursor_lane_failed(&e));
                *guard = None;
                None
            }
        }
    }

    /// Sends one message of the sound, on the lane or the link, and pushes
    /// it out. A packet for a link that holds much it has not sent yet is
    /// dropped: it would only arrive late, behind the rest, and fill what
    /// waits for a network that takes nothing.
    pub fn send_audio(&self, msg: &Message) -> io::Result<()> {
        let mut lane = self
            .lane
            .lock()
            .map_err(|_| io::Error::other("the link's audio lane is unusable"))?;
        lane.route(msg, &mut |m| {
            let mut writer = self.locked()?;
            if matches!(m, Message::AudioPacket { .. })
                && !crate::inflight::link_takes(writer.waiting())
            {
                return Ok(());
            }
            writer.send(m)?;
            writer.flush()
        })
    }

    /// Bytes the link holds that its peer has not yet taken.
    pub fn waiting(&self) -> usize {
        self.main.lock().map_or(0, |writer| writer.waiting())
    }

    /// What the link's transport says of it, for the log.
    pub fn describe(&self) -> Option<String> {
        self.main.lock().ok().and_then(|writer| writer.describe())
    }

    fn locked(&self) -> io::Result<std::sync::MutexGuard<'_, SecureWriter>> {
        self.main
            .lock()
            .map_err(|_| io::Error::other("the link's writer is unusable"))
    }
}

/// What the log says when no key could be made for the cursor lane.
fn no_cursor_lane(error: &io::Error) -> String {
    format!("cursor: no datagram lane ({error}); pointer moves go on the link")
}

/// What the log says when the cursor lane fails and is let go.
fn cursor_lane_failed(error: &io::Error) -> String {
    format!("cursor: datagram lane failed ({error}); pointer moves go on the link")
}

impl MessageWriter for LinkWriter {
    fn send(&mut self, msg: &Message) -> io::Result<usize> {
        self.locked()?.send(msg)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.locked()?.flush()
    }

    fn close(&mut self) -> io::Result<()> {
        self.locked()?.close()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_lane_lines_follow_the_program_name() {
        let error = io::Error::other("gone");
        let said = |line: String| format!("{}: {}", "vitral-display", line);
        assert_eq!(
            said(cursor_lane_failed(&error)),
            "vitral-display: cursor: datagram lane failed (gone); pointer moves go on the link"
        );
        assert_eq!(
            said(no_cursor_lane(&error)),
            "vitral-display: cursor: no datagram lane (gone); pointer moves go on the link"
        );
    }
}
