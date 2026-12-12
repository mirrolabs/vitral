// SPDX-License-Identifier: AGPL-3.0-only
//! Frames: committing the queued messages, and counting the receiver's
//! acknowledgements for flow control.

use vitral_proto::Message;

use crate::{Engine, EngineError};

impl Engine {
    /// Records that the receiver presented frame `seq` of `output`.
    ///
    /// Acknowledgements may arrive late or be superseded; older ones are
    /// ignored. An acknowledgement of a frame that was never sent is an error.
    pub fn acknowledge(&mut self, output: u16, seq: u64) -> Result<(), EngineError> {
        let frames = self
            .outputs
            .get_mut(&output)
            .ok_or(EngineError::UnknownOutput(output))?;
        if seq > frames.sent {
            return Err(EngineError::InvalidAck { output, seq });
        }
        frames.acked = frames.acked.max(seq);
        Ok(())
    }

    /// The number of frames of `output` committed but not yet acknowledged;
    /// 0 for an unknown output.
    pub fn unacknowledged(&self, output: u16) -> u64 {
        self.outputs.get(&output).map_or(0, |f| f.sent - f.acked)
    }

    /// The sequence numbers of the last frame committed and of the last
    /// frame acknowledged on `output`, or `None` for an unknown output.
    pub fn frame_seqs(&self, output: u16) -> Option<(u64, u64)> {
        self.outputs.get(&output).map(|f| (f.sent, f.acked))
    }

    /// Returns true if messages are waiting for the next commit.
    pub fn has_pending(&self) -> bool {
        !self.queue.is_empty()
    }

    /// The bytes of the messages waiting for the next commit, about as the
    /// link carries them: the pixels and pictures they hold, and a few bytes
    /// for each message's fields.
    pub fn queued_bytes(&self) -> usize {
        const FIELDS: usize = 16;
        self.queue
            .iter()
            .map(|m| {
                FIELDS
                    + match m {
                        Message::LayerUpdate { data, .. }
                        | Message::VideoFrame { data, .. }
                        | Message::AudioPacket { data, .. } => data.len(),
                        Message::VideoMask { bits, .. } => bits.len(),
                        _ => 0,
                    }
            })
            .sum()
    }

    /// Drains every pending message and closes the frame of `output` with a
    /// `Commit`, stamped `sent_us` on the sender's clock.
    ///
    /// Cursor messages are moved ahead of layer messages so the pointer
    /// never waits behind pixel data. They still follow any output
    /// configuration they depend on. All other messages keep their order.
    pub fn commit(&mut self, output: u16, sent_us: u64) -> Result<Vec<Message>, EngineError> {
        self.connected()?;
        self.tiles.now = sent_us;
        let frames = self
            .outputs
            .get_mut(&output)
            .ok_or(EngineError::UnknownOutput(output))?;
        frames.sent += 1;
        let seq = frames.sent;
        self.gate.committed(output, seq);
        let (cursor, rest): (Vec<_>, Vec<_>) = self.queue.drain(..).partition(Message::is_cursor);
        let split = rest
            .iter()
            .rposition(|m| matches!(m, Message::OutputConfig { .. }))
            .map_or(0, |i| i + 1);
        let mut out: Vec<Message> = Vec::with_capacity(cursor.len() + rest.len() + 1);
        let mut rest = rest.into_iter();
        out.extend(rest.by_ref().take(split));
        out.extend(cursor);
        out.extend(rest);
        out.push(Message::Commit {
            output,
            seq,
            sent_us,
        });
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use vitral_proto::{caps, Message, Role, VERSION};

    use crate::{Engine, EngineConfig};

    #[test]
    fn frame_seqs_tracks_committed_and_acknowledged_frames() {
        let mut engine = Engine::new(EngineConfig::default());
        engine
            .accept_hello(&Message::Hello {
                version: VERSION,
                role: Role::Receiver,
                caps: caps::ALL,
            })
            .unwrap();
        assert_eq!(engine.frame_seqs(0), None);
        engine.add_output(0, 640, 480, 60_000).unwrap();
        assert_eq!(engine.frame_seqs(0), Some((0, 0)));
        engine.commit(0, 1000).unwrap();
        engine.commit(0, 2000).unwrap();
        assert_eq!(engine.frame_seqs(0), Some((2, 0)));
        engine.acknowledge(0, 1).unwrap();
        assert_eq!(engine.frame_seqs(0), Some((2, 1)));
        assert_eq!(engine.unacknowledged(0), 1);
    }

    #[test]
    fn queued_bytes_count_what_the_next_frame_carries() {
        let mut engine = Engine::new(EngineConfig::default());
        engine
            .accept_hello(&Message::Hello {
                version: VERSION,
                role: Role::Receiver,
                caps: caps::ALL,
            })
            .unwrap();
        engine.add_output(0, 64, 64, 60_000).unwrap();
        engine.create_layer(1, 0, 64, 64).unwrap();
        engine.commit(0, 0).unwrap();
        assert_eq!(engine.queued_bytes(), 0);
        // Pixels that no encoding packs: about their 4 bytes each.
        let mut state = 0x2545_f491_u32;
        let noise: Vec<u32> = (0..64 * 64)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state & 0xff_ffff
            })
            .collect();
        let area = vitral_proto::Rect::new(0, 0, 64, 64);
        engine.update_layer(1, area, &noise).unwrap();
        let queued = engine.queued_bytes();
        assert!(queued > 64 * 64 * 2, "{queued}");
        engine.commit(0, 0).unwrap();
        assert_eq!(engine.queued_bytes(), 0);
    }
}
