// SPDX-License-Identifier: AGPL-3.0-only
//! WebSocket messages, each carrying one record of the secure link, and
//! the secure link established over them.

use std::io::{self, BufReader, BufWriter, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::Mutex;
use std::time::Instant;

use crate::handshake::MAX_RECORD;
use crate::identity::TrustStore;
use crate::secure::{
    establish_shared, LocalEnd, Pairing, RecordRead, RecordWrite, SecureLink, Timed, PREAMBLE,
};

use super::http::REQUEST_TIMEOUT;
use super::{bad, WebSocket};

/// Maximum WebSocket frames (data fragments + interleaved control frames)
/// accepted while assembling one Vitral record, preventing empty-frame loops.
const MAX_FRAMES_PER_RECORD: usize = 64;

/// The next binary WebSocket message of `stream`, at most [`MAX_RECORD`]
/// bytes; `None` once the peer closed the connection. Every length comes
/// from the peer and is checked before anything is allocated.
pub(super) fn read_message(stream: &mut impl Read) -> io::Result<Option<Vec<u8>>> {
    let mut message = Vec::new();
    let mut started = false;
    let mut frames = 0usize;
    loop {
        frames += 1;
        if frames > MAX_FRAMES_PER_RECORD {
            return Err(bad("too many frames in one message"));
        }
        let mut head = [0u8; 2];
        match stream.read(&mut head[..1])? {
            0 => return Ok(None),
            _ => stream.read_exact(&mut head[1..])?,
        }
        let fin = head[0] & 0x80 != 0;
        let opcode = head[0] & 0x0f;
        if head[0] & 0x70 != 0 {
            return Err(bad("frame with an extension that was not agreed"));
        }
        if head[1] & 0x80 == 0 {
            return Err(bad("unmasked frame from the browser"));
        }
        let len = match head[1] & 0x7f {
            126 => {
                let mut b = [0u8; 2];
                stream.read_exact(&mut b)?;
                u64::from(u16::from_be_bytes(b))
            }
            127 => {
                let mut b = [0u8; 8];
                stream.read_exact(&mut b)?;
                u64::from_be_bytes(b)
            }
            n => u64::from(n),
        };
        let control = opcode & 0x8 != 0;
        let room = if control {
            // Control frames are short and never fragmented.
            if !fin {
                return Err(bad("fragmented control frame"));
            }
            125
        } else {
            MAX_RECORD - message.len()
        };
        let len = usize::try_from(len)
            .ok()
            .filter(|&len| len <= room)
            .ok_or_else(|| bad("message too large"))?;
        let mut mask = [0u8; 4];
        stream.read_exact(&mut mask)?;
        let mut payload = vec![0u8; len];
        stream.read_exact(&mut payload)?;
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= mask[i % 4];
        }
        match (opcode, started) {
            // A binary message, or the next fragment of one.
            (0x2, false) | (0x0, true) => message.extend_from_slice(&payload),
            (0x8, _) => return Ok(None),
            // Ping and pong: browsers do not send pings on their own.
            (0x9 | 0xa, _) => continue,
            _ => return Err(bad("unexpected message type")),
        }
        started = true;
        if fin {
            return Ok(Some(message));
        }
    }
}

/// Reads WebSocket messages, one record each.
struct WsReader {
    stream: BufReader<Timed>,
}

impl RecordRead for WsReader {
    fn read_record(&mut self) -> io::Result<Option<Vec<u8>>> {
        read_message(&mut self.stream)
    }

    fn set_deadline(&mut self, deadline: Option<Instant>) {
        self.stream.get_mut().set_deadline(deadline);
    }
}

/// Writes WebSocket messages, one record each.
struct WsWriter {
    stream: BufWriter<TcpStream>,
}

impl WsWriter {
    fn write_frame(&mut self, opcode: u8, payload: &[u8]) -> io::Result<()> {
        let mut head = vec![0x80 | opcode];
        match payload.len() {
            n if n < 126 => head.push(n as u8),
            n if n <= 0xffff => {
                head.push(126);
                head.extend_from_slice(&(n as u16).to_be_bytes());
            }
            n => {
                head.push(127);
                head.extend_from_slice(&(n as u64).to_be_bytes());
            }
        }
        self.stream.write_all(&head)?;
        self.stream.write_all(payload)
    }
}

impl RecordWrite for WsWriter {
    fn write_record(&mut self, record: &[u8]) -> io::Result<()> {
        self.write_frame(0x2, record)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }

    fn close(&mut self) -> io::Result<()> {
        self.write_frame(0x8, &[])?;
        self.stream.flush()?;
        self.stream.get_ref().shutdown(Shutdown::Write)
    }
}

/// Runs the handshake and, if needed, pairing over a WebSocket.
pub fn establish(
    ws: WebSocket,
    local_end: &LocalEnd<'_>,
    trust: &Mutex<TrustStore>,
    pairing: &mut dyn Pairing,
) -> io::Result<SecureLink> {
    let local = ws.stream.local_addr().ok().map(|a| a.ip());
    let mut reader = WsReader { stream: ws.reader };
    // Time spent waiting for the sender to be free is not the browser's.
    reader.set_deadline(Some(Instant::now() + REQUEST_TIMEOUT));
    let mut writer = WsWriter {
        stream: BufWriter::with_capacity(1 << 20, ws.stream),
    };
    writer.write_record(&PREAMBLE)?;
    writer.flush()?;
    if reader.read_record()?.as_deref() != Some(&PREAMBLE[..]) {
        return Err(bad("the browser does not speak the secure Vitral link"));
    }
    let mut link = establish_shared(
        Box::new(reader),
        crate::secure::writes_for(local_end.side, Box::new(writer))?,
        local_end,
        trust,
        pairing,
    )?;
    link.local = local;
    Ok(link)
}
