// SPDX-License-Identifier: AGPL-3.0-only
//! TCP link. Nagle's algorithm is disabled: every commit is flushed at once.

use std::io::{self, BufReader, BufWriter, Write};
use std::net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs};

use vitral_proto::{decode, encode, read_frame, write_frame, Message};

use crate::{invalid, MessageReader, MessageWriter};

/// Writing half of a TCP link.
pub struct TcpWriter(BufWriter<TcpStream>);

/// Reading half of a TCP link.
pub struct TcpReader(BufReader<TcpStream>);

impl MessageWriter for TcpWriter {
    fn send(&mut self, msg: &Message) -> io::Result<usize> {
        let payload = encode(msg);
        write_frame(&mut self.0, &payload)?;
        Ok(payload.len() + 4)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }

    fn close(&mut self) -> io::Result<()> {
        self.0.flush()?;
        self.0.get_ref().shutdown(Shutdown::Write)
    }
}

impl MessageReader for TcpReader {
    fn recv(&mut self) -> io::Result<Option<Message>> {
        match read_frame(&mut self.0)? {
            None => Ok(None),
            Some(frame) => decode(&frame).map(Some).map_err(invalid),
        }
    }
}

/// Splits a connected stream into its two halves.
pub fn split(stream: TcpStream) -> io::Result<(TcpWriter, TcpReader)> {
    stream.set_nodelay(true)?;
    mark_interactive(&stream);
    let read = stream.try_clone()?;
    Ok((
        TcpWriter(BufWriter::with_capacity(1 << 20, stream)),
        TcpReader(BufReader::with_capacity(1 << 20, read)),
    ))
}

/// Best-effort interactive DSCP 46 (EF) and priority marking on Unix TCP links.
#[cfg(unix)]
fn mark_interactive(stream: &TcpStream) {
    const DSCP_EF_TOS: u32 = 46 << 2;
    let sock = socket2::SockRef::from(stream);
    match stream.local_addr() {
        Ok(addr) if addr.is_ipv6() => {
            let _ = sock.set_tclass_v6(DSCP_EF_TOS);
        }
        _ => {
            let _ = sock.set_tos_v4(DSCP_EF_TOS);
        }
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let _ = sock.set_priority(6);
}

#[cfg(not(unix))]
fn mark_interactive(_stream: &TcpStream) {}

/// Connects to a receiver.
pub fn connect<A: ToSocketAddrs>(addr: A) -> io::Result<(TcpWriter, TcpReader)> {
    split(TcpStream::connect(addr)?)
}

/// Waits for one sender to connect.
pub fn accept_one(listener: &TcpListener) -> io::Result<(TcpWriter, TcpReader)> {
    let (stream, _) = listener.accept()?;
    split(stream)
}
