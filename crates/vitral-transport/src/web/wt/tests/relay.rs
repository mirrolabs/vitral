// SPDX-License-Identifier: AGPL-3.0-only
//! A crowded Wi-Fi between a browser and the WebTransport server, as
//! `scripts/lossy-udp.py` makes one: what the server sends passes at a
//! fixed rate through a queue of a fixed length, and a datagram that finds
//! it full is dropped; the browser's pass at once. Both are delayed by a
//! round trip's time, all of it on the way down.

use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// A relay running; stopped when dropped.
pub(super) struct Relay {
    /// Where the browser sends, on 127.0.0.1.
    pub(super) port: u16,
    stop: Arc<AtomicBool>,
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Starts a relay to `server` that carries `mbit` megabits a second down,
/// through a queue of `queue`, with a round trip of `rtt`.
pub(super) fn start(
    server: SocketAddr,
    mbit: f64,
    queue: Duration,
    rtt: Duration,
) -> io::Result<Relay> {
    let near = UdpSocket::bind("127.0.0.1:0")?;
    let far = UdpSocket::bind("127.0.0.1:0")?;
    far.connect(server)?;
    for socket in [&near, &far] {
        socket.set_read_timeout(Some(Duration::from_millis(50)))?;
    }
    let port = near.local_addr()?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let browser = Arc::new(Mutex::new(None::<SocketAddr>));
    {
        let (near, far, stop, browser) = (
            near.try_clone()?,
            far.try_clone()?,
            stop.clone(),
            browser.clone(),
        );
        thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while !stop.load(Ordering::Relaxed) {
                if let Ok((len, from)) = near.recv_from(&mut buf) {
                    *browser.lock().unwrap() = Some(from);
                    let _ = far.send(&buf[..len]);
                }
            }
        });
    }
    let (due, later) = mpsc::channel::<(Instant, Vec<u8>)>();
    let stopped = stop.clone();
    thread::spawn(move || {
        let stop = stopped;
        let bytes_per_s = mbit * 1e6 / 8.0;
        let mut free_at = Instant::now();
        let mut buf = [0u8; 2048];
        while !stop.load(Ordering::Relaxed) {
            let Ok(len) = far.recv(&mut buf) else {
                continue;
            };
            let now = Instant::now();
            let start = free_at.max(now);
            if start - now > queue {
                continue;
            }
            free_at = start + Duration::from_secs_f64(len as f64 / bytes_per_s);
            if due.send((free_at + rtt, buf[..len].to_vec())).is_err() {
                return;
            }
        }
    });
    thread::spawn(move || {
        while let Ok((at, datagram)) = later.recv() {
            thread::sleep(at.saturating_duration_since(Instant::now()));
            if let Some(to) = *browser.lock().unwrap() {
                let _ = near.send_to(&datagram, to);
            }
        }
    });
    Ok(Relay { port, stop })
}
