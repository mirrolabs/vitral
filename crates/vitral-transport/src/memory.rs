// SPDX-License-Identifier: AGPL-3.0-only
//! In-process link. Messages are still encoded and decoded, so byte counts
//! and wire validation match a real link.

use std::io;
use std::sync::mpsc::{channel, Receiver, Sender};

use vitral_proto::{decode, encode, Message};

use crate::{invalid, MessageReader, MessageWriter};

pub struct MemoryWriter(Option<Sender<Vec<u8>>>);
pub struct MemoryReader(Receiver<Vec<u8>>);

/// Creates a one-way in-memory link.
pub fn pair() -> (MemoryWriter, MemoryReader) {
    let (tx, rx) = channel();
    (MemoryWriter(Some(tx)), MemoryReader(rx))
}

impl MessageWriter for MemoryWriter {
    fn send(&mut self, msg: &Message) -> io::Result<usize> {
        let payload = encode(msg);
        let n = payload.len() + 4;
        let closed = || io::Error::new(io::ErrorKind::BrokenPipe, "link closed");
        self.0
            .as_ref()
            .ok_or_else(closed)?
            .send(payload)
            .map_err(|_| closed())?;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn close(&mut self) -> io::Result<()> {
        self.0 = None;
        Ok(())
    }
}

impl MemoryReader {
    /// Returns the next message if one is already waiting.
    pub fn try_recv(&mut self) -> io::Result<Option<Message>> {
        match self.0.try_recv() {
            Ok(p) => decode(&p).map(Some).map_err(invalid),
            Err(_) => Ok(None),
        }
    }
}

impl MessageReader for MemoryReader {
    fn recv(&mut self) -> io::Result<Option<Message>> {
        match self.0.recv() {
            Ok(p) => decode(&p).map(Some).map_err(invalid),
            Err(_) => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_cross_the_link() {
        let (mut w, mut r) = pair();
        let msg = Message::LayerDestroy { layer: 3 };
        assert_eq!(w.send(&msg).unwrap(), 4 + 5);
        assert_eq!(r.recv().unwrap(), Some(msg.clone()));
        w.close().unwrap();
        assert_eq!(r.recv().unwrap(), None);
        assert!(w.send(&msg).is_err());
    }
}
