// SPDX-License-Identifier: AGPL-3.0-only
//! The audio lane of a WebTransport link ([`crate::audio_lane`]): a QUIC
//! unidirectional stream to the browser, opened when the sender first sends
//! it sound, whose data QUIC sends before that of the link's stream. The
//! pictures the link holds, up to its whole send window, then never stand
//! between a packet of sound and the network.

use std::io;
use std::sync::{mpsc, Arc};
use std::time::Duration;

use tokio::sync::mpsc as async_mpsc;
use wtransport::{Connection, SendStream};

use super::watch::{named, Task, Watch};
use crate::audio_lane::{framed, AudioLaneLink, PREAMBLE};

/// How long the stream may take to open before the sound stays on the
/// link's stream.
const OPEN_TIMEOUT: Duration = Duration::from_secs(2);
/// Records queued for the stream: 160 ms of sound, more than the sender
/// queues for a link. A lane that holds that many takes no more for now
/// ([`AudioLaneLink::full`]): the sender's sound, shared by every device, never
/// waits for one whose network takes nothing.
const QUEUED: usize = 16;
/// QUIC sends the data of a stream of higher priority first; the link's
/// stream has the default, 0.
pub(super) const PRIORITY: i32 = 1;

enum Command {
    /// Opens the stream, then says whether it opened.
    Open(mpsc::Sender<io::Result<()>>),
    /// Bytes to write to the stream.
    Bytes(Vec<u8>),
}

/// The sending end of a WebTransport link's audio lane.
pub(super) struct WtLane {
    commands: async_mpsc::Sender<Command>,
    open: bool,
}

impl WtLane {
    /// The lane of `connection`, not open yet. Called on the server's
    /// runtime.
    pub(super) fn start(connection: Connection, watch: &Arc<Watch>) -> Self {
        let (commands, rx) = async_mpsc::channel(QUEUED);
        tokio::spawn(named(watch.clone(), Task::Lane, run(connection, rx)));
        Self {
            commands,
            open: false,
        }
    }

    fn queue(&self, command: Command) -> io::Result<()> {
        self.commands
            .blocking_send(command)
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "the audio lane closed"))
    }
}

impl AudioLaneLink for WtLane {
    fn open(&mut self) -> io::Result<()> {
        if self.open {
            return Ok(());
        }
        let (reply, opened) = mpsc::channel();
        self.queue(Command::Open(reply))?;
        opened.recv_timeout(OPEN_TIMEOUT).map_err(|_| {
            io::Error::new(io::ErrorKind::TimedOut, "the audio lane did not open")
        })??;
        self.open = true;
        Ok(())
    }

    fn write_record(&mut self, record: &[u8]) -> io::Result<()> {
        let bytes = framed(record)?;
        self.commands
            .try_send(Command::Bytes(bytes))
            .map_err(|e| match e {
                async_mpsc::error::TrySendError::Full(_) => {
                    io::Error::new(io::ErrorKind::WouldBlock, "the audio lane is full")
                }
                async_mpsc::error::TrySendError::Closed(_) => {
                    io::Error::new(io::ErrorKind::BrokenPipe, "the audio lane closed")
                }
            })
    }

    fn full(&self) -> bool {
        self.commands.capacity() == 0
    }
}

/// Opens the stream when asked, then writes what is queued, until the
/// sender lets go of the lane or the stream fails.
async fn run(connection: Connection, mut commands: async_mpsc::Receiver<Command>) {
    let mut connection = Some(connection);
    let mut stream: Option<SendStream> = None;
    while let Some(command) = commands.recv().await {
        match command {
            Command::Open(reply) => {
                // Held only until the stream opens: the link's own stream
                // decides when the session ends.
                let Some(connection) = connection.take() else {
                    let _ = reply.send(Ok(()));
                    continue;
                };
                match open(&connection).await {
                    Ok(opened) => {
                        stream = Some(opened);
                        let _ = reply.send(Ok(()));
                    }
                    Err(e) => {
                        let _ = reply.send(Err(e));
                        return;
                    }
                }
            }
            Command::Bytes(bytes) => {
                let Some(stream) = stream.as_mut() else {
                    return;
                };
                if stream.write_all(&bytes).await.is_err() {
                    return;
                }
            }
        }
    }
    if let Some(mut stream) = stream {
        let _ = stream.finish().await;
    }
}

/// Opens the stream, before the link's in QUIC's order, and writes the
/// preamble.
async fn open(connection: &Connection) -> io::Result<SendStream> {
    let lost = |e: &dyn std::fmt::Display| io::Error::other(format!("audio lane: {e}"));
    let opening = connection.open_uni().await.map_err(|e| lost(&e))?;
    let mut stream = opening.await.map_err(|e| lost(&e))?;
    stream.set_priority(PRIORITY);
    stream.write_all(&PREAMBLE).await.map_err(|e| lost(&e))?;
    Ok(stream)
}
