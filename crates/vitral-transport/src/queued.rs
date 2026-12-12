// SPDX-License-Identifier: AGPL-3.0-only
//! A sender's writes that never wait for the peer: the records of a link
//! over TCP or WebSocket go to a thread of its own, which writes them to the
//! socket, and the sender's thread only queues them.
//!
//! A socket write waits while the peer reads nothing, up to the link's
//! write timeout (30 s). A sender wrote its frames from the thread that
//! serves a screen, under the lock its sound shares: a device that stopped
//! reading held every device of that screen, their input and the sound with
//! it, and the screen never saw that the device had stopped answering, which
//! lets it go after a few seconds. Queued, the bytes not yet written count
//! as waiting ([`RecordWrite::waiting`]), as those QUIC has not taken do over
//! WebTransport: the sender holds its next frames back, merged, as it does
//! there. Past [`MOST_WAITING`], the link counts as lost.

use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;

use crate::secure::RecordWrite;

/// Queued bytes above which the link is considered lost.
///
/// Flow control keeps a healthy link's queue to about one frame beyond a
/// few hundred kilobytes, so only a peer that has stopped reading gets here.
pub(crate) const MOST_WAITING: usize = 16 << 20;
/// Records gathered before they go to the writing thread without a flush.
const BATCH: usize = 64 << 10;

enum Command {
    /// Records to write.
    Records {
        records: Vec<Vec<u8>>,
        /// Whether the socket is flushed after them.
        flush: bool,
    },
    Close,
}

/// The writing half of a link, its writes done by a thread of its own.
///
/// The thread ends when the link is closed, when a write fails, or when the
/// `Queued` is dropped and the thread has written what was queued.
pub(crate) struct Queued {
    to: mpsc::Sender<Command>,
    batch: Vec<Vec<u8>>,
    batched: usize,
    waiting: Arc<AtomicUsize>,
    failed: Arc<Mutex<Option<io::Error>>>,
}

impl Queued {
    /// Writes through `inner` in a thread of its own.
    pub(crate) fn start(inner: Box<dyn RecordWrite>) -> io::Result<Self> {
        let (to, from) = mpsc::channel();
        let waiting = Arc::new(AtomicUsize::new(0));
        let failed = Arc::new(Mutex::new(None));
        let (left, error) = (Arc::clone(&waiting), Arc::clone(&failed));
        thread::Builder::new()
            .name("link writer".into())
            .spawn(move || {
                if let Err(e) = write_all(inner, &from, &left) {
                    if let Ok(mut failed) = error.lock() {
                        *failed = Some(e);
                    }
                }
            })?;
        Ok(Self {
            to,
            batch: Vec::new(),
            batched: 0,
            waiting,
            failed,
        })
    }

    /// Why the writing thread stopped, if it did: the next write fails.
    fn failure(&self) -> io::Error {
        let why = self
            .failed
            .lock()
            .ok()
            .and_then(|f| f.as_ref().map(|e| (e.kind(), e.to_string())));
        match why {
            Some((kind, text)) => io::Error::new(kind, text),
            None => io::Error::new(io::ErrorKind::BrokenPipe, "the link's writer stopped"),
        }
    }

    fn queue(&mut self, flush: bool) -> io::Result<()> {
        if self.batch.is_empty() && !flush {
            return Ok(());
        }
        let records = std::mem::take(&mut self.batch);
        self.batched = 0;
        self.to
            .send(Command::Records { records, flush })
            .map_err(|_| self.failure())
    }
}

impl RecordWrite for Queued {
    fn write_record(&mut self, record: &[u8]) -> io::Result<()> {
        if self.waiting.load(Ordering::Relaxed) + record.len() > MOST_WAITING {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the peer takes nothing of what waits for it",
            ));
        }
        self.waiting.fetch_add(record.len(), Ordering::Relaxed);
        self.batch.push(record.to_vec());
        self.batched += record.len();
        if self.batched >= BATCH {
            self.queue(false)?;
        }
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.queue(true)
    }

    fn close(&mut self) -> io::Result<()> {
        self.queue(true)?;
        self.to.send(Command::Close).map_err(|_| self.failure())
    }

    fn waiting(&self) -> usize {
        self.waiting.load(Ordering::Relaxed)
    }
}

/// Writes what arrives on `from` through `inner` until the link closes,
/// counting down `waiting` as records are written (each counted before it
/// was queued).
fn write_all(
    mut inner: Box<dyn RecordWrite>,
    from: &mpsc::Receiver<Command>,
    waiting: &AtomicUsize,
) -> io::Result<()> {
    while let Ok(command) = from.recv() {
        match command {
            Command::Records { records, flush } => {
                for record in records {
                    inner.write_record(&record)?;
                    waiting.fetch_sub(record.len(), Ordering::Relaxed);
                }
                if flush {
                    inner.flush()?;
                }
            }
            Command::Close => return inner.close(),
        }
    }
    // The sender let go of the link without closing it.
    inner.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// What a socket does: records, flushes and the close, in order; it
    /// waits on `gate` before each record when given one, as a socket whose
    /// peer reads nothing, and fails once `fail` records were written.
    struct Socket {
        log: Arc<Mutex<Vec<String>>>,
        gate: Option<mpsc::Receiver<()>>,
        fail: Option<usize>,
    }

    impl RecordWrite for Socket {
        fn write_record(&mut self, record: &[u8]) -> io::Result<()> {
            if let Some(gate) = &self.gate {
                let _ = gate.recv();
            }
            let mut log = self.log.lock().unwrap();
            if self.fail.is_some_and(|n| log.len() >= n) {
                return Err(io::Error::new(io::ErrorKind::ConnectionReset, "reset"));
            }
            log.push(format!("{}", record.len()));
            Ok(())
        }
        fn flush(&mut self) -> io::Result<()> {
            self.log.lock().unwrap().push("flush".into());
            Ok(())
        }
        fn close(&mut self) -> io::Result<()> {
            self.log.lock().unwrap().push("close".into());
            Ok(())
        }
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(5), "{what}");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn records_go_in_order_and_what_waits_is_counted() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let (open, gate) = mpsc::channel();
        let socket = Socket {
            log: Arc::clone(&log),
            gate: Some(gate),
            fail: None,
        };
        let mut writer = Queued::start(Box::new(socket)).unwrap();
        writer.write_record(&[0; 3]).unwrap();
        writer.write_record(&[0; 5]).unwrap();
        writer.flush().unwrap();
        assert_eq!(writer.waiting(), 8, "not written yet");
        open.send(()).unwrap();
        open.send(()).unwrap();
        writer.close().unwrap();
        until("the records were not written", || {
            log.lock().unwrap().last().map(String::as_str) == Some("close")
        });
        assert_eq!(*log.lock().unwrap(), ["3", "5", "flush", "flush", "close"]);
        assert_eq!(writer.waiting(), 0);
    }

    #[test]
    fn a_peer_that_reads_nothing_never_holds_the_writer() {
        // The socket never takes a record, as a peer that stopped reading
        // behind a full socket buffer.
        let (_closed, gate) = mpsc::channel();
        let socket = Socket {
            log: Arc::default(),
            gate: Some(gate),
            fail: None,
        };
        let mut writer = Queued::start(Box::new(socket)).unwrap();
        let record = vec![0; 60_000];
        let start = Instant::now();
        let mut written = 0;
        let error = loop {
            match writer.write_record(&record).and_then(|()| writer.flush()) {
                Ok(()) => written += record.len(),
                Err(e) => break e,
            }
        };
        assert!(start.elapsed() < Duration::from_secs(2), "a write waited");
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(written <= MOST_WAITING && written + record.len() > MOST_WAITING);
        assert_eq!(writer.waiting(), written);
    }

    #[test]
    fn a_socket_that_fails_fails_the_next_write() {
        let socket = Socket {
            log: Arc::default(),
            gate: None,
            fail: Some(1),
        };
        let mut writer = Queued::start(Box::new(socket)).unwrap();
        writer.write_record(&[1]).unwrap();
        writer.write_record(&[2]).unwrap();
        writer.flush().unwrap();
        let mut error = None;
        until("the failure was not passed on", || {
            error = writer
                .write_record(&[3])
                .and_then(|()| writer.flush())
                .err();
            error.is_some()
        });
        assert_eq!(error.unwrap().kind(), io::ErrorKind::ConnectionReset);
    }
}
