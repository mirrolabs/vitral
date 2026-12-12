// SPDX-License-Identifier: AGPL-3.0-only
//! Secure links over WebTransport, for receiver pages served by a website
//! (docs/browser-link.md).
//!
//! The browser opens a WebTransport session to the sender, naming the
//! sender's certificate by its fingerprint, then one bidirectional stream.
//! The stream carries the secure link as TCP does (spec section 3.1): the
//! preamble, then records, each preceded by its length (`u16`).
//!
//! The server runs on an asynchronous runtime in a thread of its own; each
//! link is handed to the sender's threads as a [`RecordRead`] and a
//! [`RecordWrite`] that talk to it through channels, and an audio lane the
//! sender may open beside the stream ([`lane`]).

use std::io;
use std::net::SocketAddr;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tokio::sync::{mpsc as async_mpsc, OwnedSemaphorePermit, Semaphore};
use wtransport::endpoint::IncomingSession;
use wtransport::{Connection, Endpoint, RecvStream, ServerConfig};

use crate::identity::TrustStore;
use crate::secure::{establish_shared, LocalEnd, Pairing, RecordRead, SecureLink, PREAMBLE};

use super::bad;
use super::certs::{self, Schedule};
use super::quic::{self, ReadStats, Waiting};

mod lane;
mod socket;
mod watch;
mod writer;
use watch::{named, Task, Watch};
use writer::{write_records, Command, WtWriter};

/// How long a browser has to open its stream once the session is open.
const STREAM_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a browser has to ask for its session once it reached this
/// computer, and then to have it accepted: QUIC's keep-alive would
/// otherwise keep a connection that never asks open for good, and with it
/// one of the [`MAX_SESSIONS`].
const SESSION_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a session may go without a word from the browser: with a
/// keep-alive every 1 s, a live browser stays well within it across brief
/// Wi-Fi stalls.
const IDLE: Duration = Duration::from_secs(25);
/// How often QUIC sends a PING on an otherwise idle session, well below the
/// receiver's stall watchdog so NAT/Wi-Fi mappings stay warm.
const KEEP_ALIVE: Duration = Duration::from_secs(1);
/// How often the server checks whether a newer certificate should be used.
const ROTATION_CHECK: Duration = Duration::from_secs(3600);
/// Maximum concurrent WebTransport sessions accepted (matches TCP `MAX_CONNECTIONS`).
const MAX_SESSIONS: usize = 64;
/// Maximum unread records buffered per connection (~4 MiB cap) before backpressure.
const MAX_READ_QUEUE: usize = 64;
/// Bytes accumulated in `WtWriter` before sending a chunk before `flush`,
/// packing multiple small messages into single QUIC writes.
const WRITE_BUFFER: usize = 64 << 10;
/// The path of the session request; others are refused.
pub const PATH: &str = "/link";

/// A link accepted from a browser, before the secure handshake.
pub struct WtStream {
    reader: WtReader,
    writer: WtWriter,
    /// The certificates presented now and ahead, current first.
    certificates: Vec<[u8; 32]>,
    /// The address of this computer the browser reached, where known.
    local: Option<std::net::IpAddr>,
    /// The audio lane, not open yet.
    lane: lane::WtLane,
    /// Unreliable datagram lane for cursor moves, if peer negotiated datagrams.
    cursor_lane: Option<WtCursorLane>,
}

/// Sends sealed cursor datagrams over a live WebTransport `Connection`.
struct WtCursorLane(Connection);

impl crate::cursor_lane::CursorDatagramLink for WtCursorLane {
    fn send_datagram(&self, record: &[u8]) -> io::Result<()> {
        self.0.send_datagram(record).map_err(|e| lost(&e))
    }
}

/// Starts the WebTransport server on `addr` (UDP), presenting the current
/// certificate of `schedule`, and accepting sessions only from `origins`.
/// Each stream a browser opens is given to `found`.
pub fn start(
    addr: SocketAddr,
    schedule: Schedule,
    origins: Vec<String>,
    found: impl Fn(WtStream) + Send + Sync + 'static,
) -> io::Result<()> {
    let found = Arc::new(found);
    let watch = watch::start()?;
    let sessions = Arc::new(Semaphore::new(MAX_SESSIONS));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let config = move |schedule: &Schedule,
                       bound: Option<std::net::UdpSocket>|
          -> io::Result<ServerConfig> {
        let certificate = schedule
            .current(certs::now())
            .ok_or_else(|| bad("no valid certificate"))?;
        let builder = ServerConfig::builder();
        let with_bind = match bound {
            Some(udp) => builder.with_bind_socket(udp),
            None => builder.with_bind_address(addr),
        };
        Ok(with_bind
            .with_custom_tls_and_transport(
                super::tls::server(&certificate.tls_identity()?)?,
                quic::transport(),
            )
            .keep_alive_interval(Some(KEEP_ALIVE))
            // A browser that stops answering, as on a phone gone to sleep,
            // ends its session instead of holding it open.
            .max_idle_timeout(Some(IDLE))
            .map_err(|_| bad("idle timeout"))?
            .build())
    };
    let endpoint = {
        let _guard = runtime.enter();
        Endpoint::server(config(&schedule, Some(socket::bind(addr)?))?)?
    };
    thread::Builder::new()
        .name("webtransport".into())
        .spawn(move || {
            runtime.block_on(async move {
                tokio::spawn(named(watch.clone(), Task::Beat, watch::beat(watch.clone())));
                let mut current = schedule.current(certs::now()).map(|c| c.not_before);
                let mut rotation = tokio::time::interval(ROTATION_CHECK);
                loop {
                    tokio::select! {
                        incoming = endpoint.accept() => {
                            let Ok(permit) = sessions.clone().try_acquire_owned() else {
                                watch.say(format!(
                                    "vitral: link: WebTransport session limit ({MAX_SESSIONS}) \
                                     reached; turning away {}",
                                    incoming.remote_address()
                                ));
                                continue;
                            };
                            let (origins, found) = (origins.clone(), found.clone());
                            let watch = watch.clone();
                            let ahead = schedule
                                .fingerprints(certs::now(), vitral_proto::MAX_CERTIFICATES);
                            // Each attempt is said, with why it failed: a
                            // device that does not connect can then be told
                            // from one that never reaches this computer.
                            let accepting = async move {
                                match accept(incoming, &origins, permit, &watch).await {
                                    Ok(mut stream) => {
                                        stream.certificates = ahead;
                                        found(stream)
                                    }
                                    Err(why) => watch.say(format!(
                                        "vitral: link: a browser reached this computer by \
                                         WebTransport and was turned away: {why}"
                                    )),
                                }
                            };
                            tokio::spawn(accepting);
                        }
                        _ = rotation.tick() => {
                            let now = certs::now();
                            let newest = schedule.current(now).map(|c| c.not_before);
                            if newest != current {
                                if let Ok(c) = config(&schedule, None) {
                                    if endpoint.reload_config(c, false).is_ok() {
                                        current = newest;
                                    }
                                }
                            }
                        }
                    }
                }
            });
        })?;
    Ok(())
}

/// Accepts a session from an allowed origin and its first stream; or says
/// why not.
async fn accept(
    incoming: IncomingSession,
    origins: &[String],
    session_permit: OwnedSemaphorePermit,
    watch: &Arc<Watch>,
) -> Result<WtStream, String> {
    let from = incoming.remote_address();
    let request = within(SESSION_TIMEOUT, incoming)
        .await
        .ok_or_else(|| format!("from {from}, the page asked for no session in time"))?
        .map_err(|e| format!("from {from}, the secure session did not open ({e})"))?;
    let origin = request.origin().unwrap_or("no page").to_owned();
    let allowed = origins.contains(&origin);
    if !allowed || request.path() != PATH {
        let path = request.path().to_owned();
        request.forbidden().await;
        return Err(format!(
            "from {from}, {origin}{path} is not a page and path this computer serves"
        ));
    }
    let connection = within(SESSION_TIMEOUT, request.accept())
        .await
        .ok_or_else(|| format!("from {from}, the session was not accepted in time"))?
        .map_err(|e| format!("from {from}, the session was not accepted ({e})"))?;
    // A page tries a second session beside a first that is slow to open,
    // and closes the one it does not take (`www/transport.js`). It also
    // holds a new link opened beside one that went silent before its
    // stream, and closes it if the old link answers again (`vitral-web`'s
    // `standby`).
    let (send, recv) = match tokio::time::timeout(STREAM_TIMEOUT, connection.accept_bi()).await {
        Ok(Ok(streams)) => streams,
        Ok(Err(e)) => {
            return Err(format!(
                "from {from}, the page closed the session before opening a stream \
                 ({e}): a second try or a new link it did not need, or a probe"
            ))
        }
        Err(_) => return Err(format!("from {from}, the page opened no stream")),
    };
    watch.say(format!(
        "vitral: link: a browser reached this computer by WebTransport from {from}"
    ));
    let (records, reader_rx) = mpsc::channel();
    let read_budget = Arc::new(Semaphore::new(MAX_READ_QUEUE));
    let read_stats = ReadStats::default();
    let reading = read_records(recv, records, Arc::clone(&read_budget), read_stats.clone());
    tokio::spawn(named(watch.clone(), Task::Read, reading));
    let (writer_tx, commands) = async_mpsc::unbounded_channel();
    let waiting = Waiting::default();
    let quic = connection.quic_connection().clone();
    let local = quic.local_ip();
    let lane = lane::WtLane::start(connection.clone(), watch);
    let cursor_lane = connection
        .max_datagram_size()
        .filter(|&max| max >= crate::cursor_lane::RECORD_LEN)
        .map(|_| WtCursorLane(connection.clone()));
    let writing = write_records(connection, send, commands, waiting.clone(), session_permit);
    tokio::spawn(named(watch.clone(), Task::Write, writing));
    Ok(WtStream {
        reader: WtReader {
            records: reader_rx,
            read_budget,
            deadline: None,
        },
        writer: WtWriter {
            commands: writer_tx,
            buf: Vec::new(),
            waiting,
            read: read_stats,
            quic: Some(quic),
            watch: Some(watch.clone()),
        },
        certificates: Vec::new(),
        local,
        lane,
        cursor_lane,
    })
}

/// What `future` gives, or `None` if it takes longer than `limit`.
async fn within<T>(limit: Duration, future: impl std::future::IntoFuture<Output = T>) -> Option<T> {
    tokio::time::timeout(limit, future).await.ok()
}

type Received = io::Result<Option<Vec<u8>>>;

/// Reads the preamble, then records; acquires one `budget` permit per record.
async fn read_records(
    mut recv: RecvStream,
    out: mpsc::Sender<Received>,
    budget: Arc<Semaphore>,
    stats: ReadStats,
) {
    let Ok(permit) = budget.acquire().await else {
        return;
    };
    permit.forget();
    let mut preamble = [0u8; PREAMBLE.len()];
    if let Err(e) = recv.read_exact(&mut preamble).await {
        let _ = out.send(Err(lost(&e)));
        return;
    }
    if out.send(Ok(Some(preamble.to_vec()))).is_err() {
        return;
    }
    loop {
        let Ok(permit) = budget.acquire().await else {
            return;
        };
        permit.forget();
        let item = next_record(&mut recv).await;
        if let Ok(Some(record)) = &item {
            stats.record(record.len() + 2);
        }
        let ended = !matches!(item, Ok(Some(_)));
        if out.send(item).is_err() || ended {
            return;
        }
    }
}

/// The next record of the stream, or `None` at its end.
async fn next_record(recv: &mut RecvStream) -> Received {
    let mut len = [0u8; 2];
    loop {
        match recv.read(&mut len[..1]).await.map_err(|e| lost(&e))? {
            None => return Ok(None),
            Some(0) => continue,
            Some(_) => break,
        }
    }
    recv.read_exact(&mut len[1..]).await.map_err(|e| lost(&e))?;
    let mut record = vec![0u8; usize::from(u16::from_le_bytes(len))];
    recv.read_exact(&mut record).await.map_err(|e| lost(&e))?;
    Ok(Some(record))
}

fn lost(e: &dyn std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionReset, format!("web link: {e}"))
}

/// The reading half, for the sender's threads.
struct WtReader {
    records: mpsc::Receiver<Received>,
    read_budget: Arc<Semaphore>,
    deadline: Option<Instant>,
}

impl Drop for WtReader {
    fn drop(&mut self) {
        self.read_budget.close();
    }
}

impl RecordRead for WtReader {
    fn read_record(&mut self) -> io::Result<Option<Vec<u8>>> {
        let item = match self.deadline {
            None => self.records.recv().map_err(|_| ()),
            Some(deadline) => {
                let left = deadline.saturating_duration_since(Instant::now());
                match self.records.recv_timeout(left) {
                    Ok(item) => Ok(item),
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        return Err(io::Error::new(
                            io::ErrorKind::TimedOut,
                            "the browser is silent",
                        ))
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => Err(()),
                }
            }
        };
        if item.is_ok() {
            self.read_budget.add_permits(1);
        }
        // The reading task ends after passing on the end of the stream.
        item.unwrap_or(Ok(None))
    }

    fn set_deadline(&mut self, deadline: Option<Instant>) {
        self.deadline = deadline;
    }
}

/// Runs the handshake and, if needed, pairing over a WebTransport stream.
pub fn establish(
    stream: WtStream,
    local_end: &LocalEnd<'_>,
    trust: &Mutex<TrustStore>,
    pairing: &mut dyn Pairing,
) -> io::Result<SecureLink> {
    let WtStream {
        mut reader,
        mut writer,
        certificates,
        local,
        lane,
        cursor_lane,
    } = stream;
    reader.set_deadline(Some(Instant::now() + STREAM_TIMEOUT));
    writer.queue(Command::Bytes(PREAMBLE.to_vec()))?;
    if reader.read_record()?.as_deref() != Some(&PREAMBLE[..]) {
        return Err(bad("the browser does not speak the secure Vitral link"));
    }
    let mut link = establish_shared(
        Box::new(reader),
        Box::new(writer),
        local_end,
        trust,
        pairing,
    )?;
    link.certificates = certificates;
    link.local = local;
    link.audio_lane = Some(Box::new(lane));
    link.cursor_lane =
        cursor_lane.map(|c| Box::new(c) as Box<dyn crate::cursor_lane::CursorDatagramLink>);
    Ok(link)
}

#[cfg(test)]
mod tests;
