// SPDX-License-Identifier: AGPL-3.0-only
//! The QUIC side of WebTransport links: how much a link may hold on its
//! way, the bytes this side holds before QUIC takes them, and what QUIC
//! says of a link, for the log.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use quinn_proto::{FrameStats, PathStats};
use wtransport::config::QuicTransportConfig;
use wtransport::quinn;

mod losses;

/// The most bytes QUIC holds for one browser, sent and not yet
/// acknowledged or not yet sent. QUIC's own default, 10 MB, let seconds of
/// pictures queue behind a large change on a crowded Wi-Fi, where they were
/// lost in bursts and sent again later and later: the link seemed dead,
/// and a new one worked at once. Past this, the sender's thread holds its
/// next frames back, merged, until the link takes them ([`Waiting`]).
const SEND_WINDOW: u64 = 1 << 20;
/// Generous receive-side QUIC flow-control window for browser acknowledgements
/// and input so the peer stream never stalls waiting for window updates.
const RECEIVE_WINDOW: u32 = 4 << 20;

/// The transport settings of every link.
pub(super) fn transport() -> QuicTransportConfig {
    let mut config = QuicTransportConfig::default();
    config.send_window(SEND_WINDOW);
    config.stream_receive_window(quinn::VarInt::from_u32(RECEIVE_WINDOW));
    config.receive_window(quinn::VarInt::from_u32(RECEIVE_WINDOW));
    config.congestion_controller_factory(Arc::new(losses::Tolerant::default()));
    config
}

/// Records and bytes read by the server's stream reader task, for diagnostics.
#[derive(Clone, Default)]
pub(super) struct ReadStats(Arc<ReadCounters>);

#[derive(Default)]
struct ReadCounters {
    records: AtomicU64,
    bytes: AtomicU64,
}

impl ReadStats {
    /// Notes one record of `bytes` read from the browser stream.
    pub(super) fn record(&self, bytes: usize) {
        self.0.records.fetch_add(1, Ordering::Relaxed);
        self.0.bytes.fetch_add(bytes as u64, Ordering::Relaxed);
    }

    /// `(records, bytes)` read so far.
    pub(super) fn snapshot(&self) -> (u64, u64) {
        (
            self.0.records.load(Ordering::Relaxed),
            self.0.bytes.load(Ordering::Relaxed),
        )
    }
}

/// The bytes queued for a link on this side, not yet taken by QUIC.
#[derive(Clone, Default)]
pub(super) struct Waiting(Arc<AtomicUsize>);

impl Waiting {
    /// `bytes` more are queued.
    pub(super) fn add(&self, bytes: usize) {
        self.0.fetch_add(bytes, Ordering::Relaxed);
    }

    /// QUIC took `bytes` of them.
    pub(super) fn taken(&self, bytes: usize) {
        let mut now = self.0.load(Ordering::Relaxed);
        loop {
            let left = now.saturating_sub(bytes);
            match self
                .0
                .compare_exchange_weak(now, left, Ordering::Relaxed, Ordering::Relaxed)
            {
                Ok(_) => return,
                Err(seen) => now = seen,
            }
        }
    }

    /// The bytes queued now.
    pub(super) fn now(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }
}

/// What QUIC says of `connection`, with `waiting` bytes queued on this side,
/// `read` tracking records pulled off the stream, and how long ago the
/// server's thread last ran (`ran`), where known: what a link that stopped
/// answering was doing.
///
/// The blocked frames received say that the browser waited for this side's
/// flow control; those sent, that this side waited for the browser's. A
/// thread that has not run for long reads and writes nothing, whatever
/// QUIC's last counters say.
///
/// Two lines of one silence tell where the browser's messages stopped:
///
/// 1. no more datagrams: nothing at all came from the browser's device;
/// 2. more datagrams and ACK frames, no more stream frames: the browser
///    acknowledged what came, and sent none of what its page wrote;
/// 3. more stream frames, no more records: they wait on this side.
pub(super) fn describe(
    connection: &quinn::Connection,
    waiting: usize,
    read: &ReadStats,
    ran: Option<Duration>,
) -> String {
    let stats = connection.stats();
    let (records, rx_bytes) = read.snapshot();
    let tx = &stats.frame_tx;
    let tx_blocked = tx.stream_data_blocked + tx.data_blocked;
    let received = Received {
        datagrams: stats.udp_rx.datagrams,
        frames: &stats.frame_rx,
        records,
        bytes: rx_bytes,
    };
    let mut line = format_stats(&stats.path, &received, waiting);
    line.push_str(&format!(", {tx_blocked} blocked sent"));
    if let Some(ran) = ran {
        line.push_str(&format!(
            "; the WebTransport thread ran {} ms ago",
            ran.as_millis()
        ));
    }
    line
}

/// What came from the browser: UDP datagrams and QUIC frames as QUIC counts
/// them, and the records and bytes the stream's reader took.
struct Received<'a> {
    datagrams: u64,
    frames: &'a FrameStats,
    records: u64,
    bytes: u64,
}

fn format_stats(path: &PathStats, received: &Received<'_>, waiting: usize) -> String {
    let rx = received.frames;
    let blocked = rx.stream_data_blocked + rx.data_blocked;
    let aborts = if rx.reset_stream > 0 || rx.stop_sending > 0 {
        format!(
            ", {} reset, {} stop_sending",
            rx.reset_stream, rx.stop_sending
        )
    } else {
        String::new()
    };
    format!(
        "QUIC: round trip {} ms (shortest {} ms), congestion window {} KB, \
         {} of {} packets lost, {} congestion events, {} KB waiting here; \
         rx {} datagrams, {} ACK frames, {} stream frames, {} records ({} KB), \
         {} blocked received{aborts}",
        path.rtt.as_millis(),
        path.min_rtt.as_millis(),
        path.cwnd / 1024,
        path.lost_packets,
        path.sent_packets,
        path.congestion_events,
        waiting / 1024,
        received.datagrams,
        rx.acks,
        rx.stream,
        received.records,
        received.bytes / 1024,
        blocked,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_waits_is_counted_until_quic_takes_it() {
        let waiting = Waiting::default();
        let writer = waiting.clone();
        writer.add(64 << 10);
        writer.add(10);
        assert_eq!(waiting.now(), (64 << 10) + 10);
        waiting.taken(64 << 10);
        assert_eq!(waiting.now(), 10);
        waiting.taken(100);
        assert_eq!(waiting.now(), 0, "never below nothing");
    }

    #[test]
    fn read_stats_and_description_report_receive_path() {
        let read = ReadStats::default();
        read.record(1024);
        read.record(2048);
        assert_eq!(read.snapshot(), (2, 3072));

        let path = PathStats::default();
        let mut rx = FrameStats::default();
        rx.acks = 70;
        rx.stream = 42;
        rx.stream_data_blocked = 1;
        rx.data_blocked = 2;
        fn received(frames: &FrameStats) -> Received<'_> {
            Received {
                datagrams: 90,
                frames,
                records: 12,
                bytes: 3072,
            }
        }
        let line = format_stats(&path, &received(&rx), 4096);
        assert!(line.contains("4 KB waiting here"), "{line}");
        assert!(
            line.contains(
                "rx 90 datagrams, 70 ACK frames, 42 stream frames, 12 records (3 KB), 3 blocked"
            ),
            "{line}"
        );
        assert!(!line.contains("reset"), "{line}");

        rx.reset_stream = 1;
        rx.stop_sending = 2;
        let aborted = format_stats(&path, &received(&rx), 0);
        assert!(aborted.contains("1 reset, 2 stop_sending"), "{aborted}");
    }
}
