// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of the WebTransport link: its writer, and its audio lane beside
//! a crowded stream.

use super::*;
use crate::secure::RecordWrite;

#[test]
fn writer_coalesces_records_until_flush() {
    let (tx, mut rx) = async_mpsc::unbounded_channel();
    let mut writer = WtWriter {
        commands: tx,
        buf: Vec::new(),
        waiting: Waiting::default(),
        read: ReadStats::default(),
        quic: None,
        watch: None,
    };
    writer.write_record(&[1, 2, 3]).unwrap();
    writer.write_record(&[4, 5]).unwrap();
    assert!(rx.try_recv().is_err());
    assert_eq!(writer.waiting(), 9, "what is held counts as waiting");
    writer.flush().unwrap();
    assert_eq!(writer.waiting(), 9, "queued, not yet taken by QUIC");
    let Some(Command::Bytes(chunk)) = rx.try_recv().ok() else {
        panic!("expected coalesced bytes");
    };
    assert_eq!(chunk, vec![3, 0, 1, 2, 3, 2, 0, 4, 5]);
    assert!(rx.try_recv().is_err());
}

#[test]
fn a_browser_that_takes_nothing_never_holds_the_writer() {
    // Nothing takes the queued chunks, as when QUIC holds its whole send
    // window for a browser that reads nothing: queuing does not wait, and
    // fails once too much waits.
    let (tx, _rx) = async_mpsc::unbounded_channel();
    let mut writer = WtWriter {
        commands: tx,
        buf: Vec::new(),
        waiting: Waiting::default(),
        read: ReadStats::default(),
        quic: None,
        watch: None,
    };
    let record = vec![0; 60_000];
    let start = Instant::now();
    let (mut flushes, mut queued) = (0, 0);
    let error = loop {
        match writer.write_record(&record).and_then(|()| writer.flush()) {
            Ok(()) => {
                flushes += 1;
                queued += record.len() + 2;
            }
            Err(e) => break e,
        }
    };
    assert!(start.elapsed() < Duration::from_secs(2), "a write waited");
    assert!(flushes > 64, "past what the queue held before: {flushes}");
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert!(queued <= writer::MOST_WAITING && queued + record.len() + 2 > writer::MOST_WAITING);
}

#[test]
fn a_browser_that_asks_for_no_session_is_given_up() {
    // A QUIC connection kept alive that never asks for its session, or
    // whose session is never accepted, holds a place only this long.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let start = Instant::now();
    let silent = std::future::pending::<()>();
    assert_eq!(
        runtime.block_on(within(Duration::from_millis(50), silent)),
        None
    );
    assert!(start.elapsed() < Duration::from_secs(5));
    let answered = async { 7 };
    assert_eq!(runtime.block_on(within(SESSION_TIMEOUT, answered)), Some(7));
}

mod acks;
mod handshake;
mod relay;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use vitral_proto::Message;
use wtransport::endpoint::ConnectOptions;
use wtransport::tls::Sha256Digest;
use wtransport::ClientConfig;

use crate::audio_lane::{AudioLaneLink, AudioOpener, AudioSealer, Records};

const ORIGIN: &str = "https://vitral.test";
/// What the sender lets wait on its side before it holds frames back
/// (`QUEUED_MOST` in vitral-sender).
const QUEUED_MOST: usize = 256 << 10;
/// How long the link is measured, and how long it fills first.
const MEASURED: Duration = Duration::from_secs(4);
const FILLING: Duration = Duration::from_secs(1);

/// When each packet of sound was sent, and how long after it arrived, in ms.
type Delays = Arc<Mutex<Vec<(Duration, f64)>>>;

/// The delays after the link filled, sorted.
fn settled(delays: &Delays) -> Vec<f64> {
    let mut d: Vec<f64> = (delays.lock().unwrap().iter())
        .filter(|(sent, _)| *sent >= FILLING)
        .map(|&(_, ms)| ms)
        .collect();
    d.sort_by(f64::total_cmp);
    d
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

/// The browser: reads the link's stream, whose records are pictures
/// (first byte 0) or sound (1, then when it was sent, in µs), and the
/// lane, whose records hold sound sealed under `key`.
async fn browser(port: u16, hash: [u8; 32], key: [u8; 32], base: Instant, on: [Delays; 2]) {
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
    let [main, lane] = on;
    let sent = Duration::from_micros;
    tokio::spawn(async move {
        let Ok(mut stream) = connection.accept_uni().await else {
            return;
        };
        let (mut records, mut opener) = (Records::default(), AudioOpener::default());
        opener.start(Some(&key));
        let mut buf = vec![0u8; 4096];
        while let Ok(Some(n)) = stream.read(&mut buf).await {
            for record in records.push(&buf[..n]).unwrap() {
                let Some(Message::AudioPacket { captured_us, .. }) = opener.open(&record).unwrap()
                else {
                    continue;
                };
                let ms = (base.elapsed() - sent(captured_us)).as_secs_f64() * 1e3;
                lane.lock().unwrap().push((sent(captured_us), ms));
            }
        }
    });
    let (mut pending, mut buf) = (Vec::new(), vec![0u8; 64 << 10]);
    while let Ok(Some(n)) = recv.read(&mut buf).await {
        pending.extend_from_slice(&buf[..n]);
        let mut at = 0;
        while let [a, b, ..] = pending[at..] {
            let len = usize::from(u16::from_le_bytes([a, b]));
            let Some(record) = pending.get(at + 2..at + 2 + len) else {
                break;
            };
            if let [1, us @ ..] = record {
                let us = u64::from_le_bytes(us[..8].try_into().unwrap());
                let ms = (base.elapsed() - sent(us)).as_secs_f64() * 1e3;
                main.lock().unwrap().push((sent(us), ms));
            }
            at += 2 + len;
        }
        pending.drain(..at);
    }
}

/// Sound sent every 10 ms on the link's stream and on the lane at once,
/// while pictures keep the stream as full as the sender lets it be, over
/// a link of `mbit` megabits a second: the delays of each, sorted.
fn audio_delays(mbit: f64) -> (Vec<f64>, Vec<f64>) {
    let dir = std::env::temp_dir().join(format!(
        "vitral-lane-test-{}-{}",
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
    let rtt = Duration::from_millis(10);
    let relay = relay::start(addr, mbit, Duration::from_millis(30), rtt).unwrap();
    let (base, key) = (Instant::now(), crate::new_lane_key().unwrap());
    let (main, lane) = (Delays::default(), Delays::default());
    let on = [main.clone(), lane.clone()];
    let port = relay.port;
    thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(browser(port, hash, key, base, on));
    });
    let stream = streams.recv_timeout(Duration::from_secs(10)).unwrap();
    let (writer, mut lane_link) = (Arc::new(Mutex::new(stream.writer)), stream.lane);
    lane_link.open().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let pictures = {
        let (writer, stop) = (writer.clone(), stop.clone());
        thread::spawn(move || {
            let mut picture = vec![0u8; 60_000];
            picture[1..]
                .iter_mut()
                .enumerate()
                .for_each(|(i, b)| *b = i as u8);
            while !stop.load(Ordering::Relaxed) {
                let mut w = writer.lock().unwrap();
                if w.waiting() > QUEUED_MOST {
                    drop(w);
                    thread::sleep(Duration::from_millis(1));
                    continue;
                }
                w.write_record(&picture).unwrap();
                w.flush().unwrap();
            }
        })
    };
    let mut sealer = AudioSealer::new(0, &key);
    let mut next = Instant::now();
    for seq in 0.. {
        if base.elapsed() > FILLING + MEASURED {
            break;
        }
        next += Duration::from_millis(10);
        thread::sleep(next.saturating_duration_since(Instant::now()));
        let us = base.elapsed().as_micros() as u64;
        let packet = Message::AudioPacket {
            seq,
            captured_us: us,
            data: vec![0xfc; 160],
        };
        lane_link
            .write_record(&sealer.seal(&packet).unwrap())
            .unwrap();
        let mut on_link = vec![1u8];
        on_link.extend_from_slice(&us.to_le_bytes());
        on_link.resize(1 + 8 + 160, 0);
        let mut w = writer.lock().unwrap();
        w.write_record(&on_link).unwrap();
        w.flush().unwrap();
    }
    stop.store(true, Ordering::Relaxed);
    pictures.join().unwrap();
    let _ = writer.lock().unwrap().close();
    drop(relay);
    let _ = std::fs::remove_dir_all(&dir);
    (settled(&main), settled(&lane))
}

#[test]
fn sound_on_the_lane_does_not_wait_behind_pictures() {
    let (main, lane) = audio_delays(20.0);
    let line = |what: &str, d: &[f64]| {
        eprintln!(
            "{what}: {} packets, delay p50 {:.1} ms, p95 {:.1} ms, max {:.1} ms",
            d.len(),
            percentile(d, 0.5),
            percentile(d, 0.95),
            percentile(d, 1.0)
        );
    };
    line("sound on the link's stream", &main);
    line("sound on the audio lane", &lane);
    assert!(lane.len() > 300 && main.len() > 100, "too few packets came");
    // On the lane, a packet waits only for the network's own queue (30 ms)
    // and its round trip (10 ms); on the stream, behind the pictures.
    assert!(percentile(&lane, 0.95) < 80.0, "the lane waited");
    assert!(percentile(&main, 0.5) > 3.0 * percentile(&lane, 0.5));
}
