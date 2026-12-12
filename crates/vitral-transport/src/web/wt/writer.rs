// SPDX-License-Identifier: AGPL-3.0-only
//! The writing half of a WebTransport link: the sender's threads queue
//! records, and a task of the server's runtime writes them to the stream.
//!
//! Queuing never waits. A queue of a fixed length made the sender's thread
//! wait once it was full, as it is when the browser takes nothing: that
//! thread serves every device of a screen, under the lock the screen's
//! sound shares, so one device that stopped reading held them all, and the
//! screen never saw that the device stopped answering, which lets it go
//! after a few seconds. What is queued and not yet taken by QUIC counts as
//! waiting ([`RecordWrite::waiting`]): the sender holds its next frames back
//! while much waits. Past [`MOST_WAITING`], the link counts as lost.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc as async_mpsc;
use tokio::sync::OwnedSemaphorePermit;
use wtransport::{quinn, Connection, SendStream};

use super::super::bad;
use super::super::quic::{self, ReadStats, Waiting};
use super::watch::Watch;
use super::WRITE_BUFFER;
use crate::secure::RecordWrite;

/// The most bytes that may wait on this side before the link counts as
/// lost: far more than a sender queues while it holds frames back (one
/// frame past a few hundred kilobytes), so only a browser that takes
/// nothing while something is written regardless of it gets there.
pub(super) const MOST_WAITING: usize = 16 << 20;

pub(super) enum Command {
    /// Bytes to write straight to the stream (preamble or framed records).
    Bytes(Vec<u8>),
    Close,
}

/// Writes what the sender's thread queues; keeps the session open until
/// the stream is closed.
pub(super) async fn write_records(
    connection: Connection,
    mut send: SendStream,
    mut commands: async_mpsc::UnboundedReceiver<Command>,
    waiting: Waiting,
    _session_permit: OwnedSemaphorePermit,
) {
    while let Some(command) = commands.recv().await {
        let mut batch = match command {
            Command::Bytes(bytes) => bytes,
            Command::Close => break,
        };
        let mut closing = false;
        while batch.len() < WRITE_BUFFER {
            match commands.try_recv() {
                Ok(Command::Bytes(more)) => batch.extend_from_slice(&more),
                Ok(Command::Close) => {
                    closing = true;
                    break;
                }
                Err(_) => break,
            }
        }
        if send.write_all(&batch).await.is_err() {
            return;
        }
        waiting.taken(batch.len());
        if closing {
            break;
        }
    }
    let _ = send.finish().await;
    // Give the browser time to read what was sent before the session ends.
    let _ = tokio::time::timeout(Duration::from_secs(3), connection.closed()).await;
}

/// The writing half, for the sender's threads.
pub(super) struct WtWriter {
    pub(super) commands: async_mpsc::UnboundedSender<Command>,
    pub(super) buf: Vec<u8>,
    /// The bytes queued and not yet taken by QUIC, read counters, and the connection.
    pub(super) waiting: Waiting,
    pub(super) read: ReadStats,
    pub(super) quic: Option<quinn::Connection>,
    /// The server thread's watchdog, which says when that thread last ran.
    pub(super) watch: Option<Arc<Watch>>,
}

impl WtWriter {
    /// Queues `command`, at once; an error if the browser left, or if it
    /// took nothing of [`MOST_WAITING`] bytes.
    pub(super) fn queue(&mut self, command: Command) -> io::Result<()> {
        if let Command::Bytes(bytes) = &command {
            if self.waiting.now() + bytes.len() > MOST_WAITING {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "the browser takes nothing of what waits for it",
                ));
            }
            self.waiting.add(bytes.len());
        }
        self.commands
            .send(command)
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "the browser left"))
    }

    fn flush_buf(&mut self) -> io::Result<()> {
        if self.buf.is_empty() {
            return Ok(());
        }
        let bytes = std::mem::take(&mut self.buf);
        self.queue(Command::Bytes(bytes))
    }
}

impl RecordWrite for WtWriter {
    fn write_record(&mut self, record: &[u8]) -> io::Result<()> {
        let len = u16::try_from(record.len()).map_err(|_| bad("record too large"))?;
        self.buf.extend_from_slice(&len.to_le_bytes());
        self.buf.extend_from_slice(record);
        if self.buf.len() >= WRITE_BUFFER {
            self.flush_buf()?;
        }
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flush_buf()
    }

    fn close(&mut self) -> io::Result<()> {
        self.flush_buf()?;
        self.queue(Command::Close)
    }

    fn waiting(&self) -> usize {
        self.waiting.now() + self.buf.len()
    }

    fn describe(&self) -> Option<String> {
        let waiting = self.waiting();
        let ran = self
            .watch
            .as_ref()
            .map(|w| w.since_beat(std::time::Instant::now()));
        self.quic
            .as_ref()
            .map(|c| quic::describe(c, waiting, &self.read, ran))
    }
}
