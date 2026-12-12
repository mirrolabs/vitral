// SPDX-License-Identifier: AGPL-3.0-only
//! Acknowledgements through a crowded WebTransport link: a sender keeps
//! three frames of pictures in flight, as its flow control does, and the
//! page acknowledges each frame as it arrives. Every acknowledgement must
//! reach the sender's reader within a few round trips, however full the
//! stream to the page is.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use wtransport::endpoint::ConnectOptions;
use wtransport::tls::Sha256Digest;
use wtransport::ClientConfig;

use super::*;

/// Frames in flight before the sender waits, as `vitral-sender` allows.
const IN_FLIGHT: u64 = 3;
/// How long the link is driven.
const DRIVEN: Duration = Duration::from_secs(4);

/// The page: reads records; one that starts with 2 ends a frame, whose
/// number follows, and is answered at once with that number.
async fn page(port: u16, hash: [u8; 32], stop: Arc<AtomicBool>) {
    let config = ClientConfig::builder()
        .with_bind_address(([127, 0, 0, 1], 0).into())
        .with_server_certificate_hashes([Sha256Digest::new(hash)])
        .build();
    let endpoint = wtransport::Endpoint::client(config).unwrap();
    let options = ConnectOptions::builder(format!("https://127.0.0.1:{port}{PATH}"))
        .add_header("origin", ORIGIN)
        .build();
    let connection = endpoint.connect(options).await.unwrap();
    let (mut send, mut recv) = connection.open_bi().await.unwrap().await.unwrap();
    send.write_all(&PREAMBLE).await.unwrap();
    let (mut pending, mut buf) = (Vec::new(), vec![0u8; 64 << 10]);
    while let Ok(Some(n)) = recv.read(&mut buf).await {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        pending.extend_from_slice(&buf[..n]);
        let mut at = 0;
        while let [a, b, ..] = pending[at..] {
            let len = usize::from(u16::from_le_bytes([a, b]));
            let Some(record) = pending.get(at + 2..at + 2 + len) else {
                break;
            };
            if let [2, seq @ ..] = record {
                let mut ack = vec![8, 0];
                ack.extend_from_slice(&seq[..8]);
                send.write_all(&ack).await.unwrap();
            }
            at += 2 + len;
        }
        pending.drain(..at);
    }
}

/// The longest an acknowledgement took, from its frame's end being queued
/// to the sender's reader, over a link of `mbit` megabits a second; and the
/// frames acknowledged.
fn longest_ack(mbit: f64) -> (Duration, u64) {
    let dir = std::env::temp_dir().join(format!(
        "vitral-acks-test-{}-{}",
        std::process::id(),
        certs::now()
    ));
    let schedule = certs::Schedule::load_or_create(&dir, certs::now()).unwrap();
    let hash = schedule.current(certs::now()).unwrap().fingerprint();
    let addr = std::net::UdpSocket::bind("127.0.0.1:0")
        .and_then(|s| s.local_addr())
        .unwrap();
    let (found, streams) = mpsc::channel();
    let found = Mutex::new(found);
    start(addr, schedule, vec![ORIGIN.into()], move |s| {
        let _ = found.lock().unwrap().send(s);
    })
    .unwrap();
    let relay = relay::start(addr, mbit, Duration::from_millis(30), Duration::ZERO).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let (port, stopping) = (relay.port, stop.clone());
    thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(page(port, hash, stopping));
    });
    let stream = streams.recv_timeout(Duration::from_secs(10)).unwrap();
    let (mut writer, mut reader) = (stream.writer, stream.reader);
    assert_eq!(
        reader.read_record().unwrap().as_deref(),
        Some(&PREAMBLE[..])
    );
    writer.queue(Command::Bytes(PREAMBLE.to_vec())).unwrap();
    // Frames end at these times; the reader finds their acknowledgements.
    let ended: Arc<Mutex<Vec<Instant>>> = Arc::default();
    let acked = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let longest = Arc::new(Mutex::new(Duration::ZERO));
    // The reader ends with the session, after the test.
    {
        let (ended, acked, longest) = (ended.clone(), acked.clone(), longest.clone());
        thread::spawn(move || {
            while let Ok(Some(record)) = reader.read_record() {
                let seq = u64::from_le_bytes(record[..8].try_into().unwrap());
                let at = ended.lock().unwrap()[seq as usize];
                let mut l = longest.lock().unwrap();
                *l = (*l).max(at.elapsed());
                acked.store(seq + 1, Ordering::Relaxed);
            }
        });
    }
    let picture = vec![0u8; 60_000];
    let start = Instant::now();
    let mut seq = 0u64;
    while start.elapsed() < DRIVEN {
        if seq >= acked.load(Ordering::Relaxed) + IN_FLIGHT || writer.waiting() > 256 << 10 {
            thread::sleep(Duration::from_millis(1));
            continue;
        }
        // A frame of a few pictures, then its end.
        for _ in 0..4 {
            writer.write_record(&picture).unwrap();
        }
        let mut end = vec![2u8];
        end.extend_from_slice(&seq.to_le_bytes());
        writer.write_record(&end).unwrap();
        ended.lock().unwrap().push(Instant::now());
        writer.flush().unwrap();
        seq += 1;
    }
    stop.store(true, Ordering::Relaxed);
    let _ = writer.close();
    drop(writer);
    drop(relay);
    let _ = std::fs::remove_dir_all(&dir);
    let longest = *longest.lock().unwrap();
    (longest, acked.load(Ordering::Relaxed))
}

#[test]
fn acknowledgements_come_back_through_a_full_stream() {
    let (longest, frames) = longest_ack(20.0);
    eprintln!("{frames} frames acknowledged, the longest after {longest:?}");
    assert!(frames > 20, "too few frames went: {frames}");
    // Each frame is 240 KB, 96 ms at 20 Mbit/s, behind at most two others
    // and the 30 ms the relay queues: well under a second.
    assert!(longest < Duration::from_millis(1000), "{longest:?}");
}
