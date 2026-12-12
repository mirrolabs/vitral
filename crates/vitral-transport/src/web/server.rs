// SPDX-License-Identifier: AGPL-3.0-only
//! The web server that keeps accepting browsers, and where it finds the
//! receiver page.

use std::io::{self};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::identity::{Identity, TrustStore};
use crate::secure::{host_name, LocalEnd, SecureLink, Side, TerminalPairing};

use super::http::accept;
use super::WebSocket;

/// Connections served at once; more are closed unanswered. A browser opens
/// a handful.
const MAX_CONNECTIONS: usize = 64;
/// Browsers that may wait for the sender to be free; more are closed, and
/// their pages try again.
const MAX_WAITING: usize = 8;
/// Secure handshakes run at once.
const MAX_HANDSHAKES: usize = 16;
/// A browser that opened a link, before the secure handshake.
pub(super) enum Incoming {
    WebSocket(WebSocket),
    #[cfg(all(feature = "webtransport", not(target_arch = "wasm32")))]
    WebTransport(super::wt::WtStream),
}

/// A web server for the receiver page, which keeps accepting browsers.
///
/// Its accepting thread runs until the process ends, also after the
/// `Server` is dropped: the listening socket stays open until then.
pub struct Server {
    links: mpsc::Receiver<Incoming>,
    /// For the WebTransport server, which hands its links over too.
    #[cfg_attr(
        not(all(feature = "webtransport", not(target_arch = "wasm32"))),
        allow(dead_code)
    )]
    found: mpsc::SyncSender<Incoming>,
}

impl Server {
    /// Serves the web receiver in `root` on `addr`.
    pub fn start(addr: &str, root: &Path) -> io::Result<Self> {
        check_root(root)?;
        let listener = TcpListener::bind(addr)?;
        let (found, links) = mpsc::sync_channel(MAX_WAITING);
        let kept = found.clone();
        let root = root.to_owned();
        let open = Arc::new(AtomicUsize::new(0));
        let accepting = move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else {
                    // Out of file descriptors, most likely: let some close.
                    thread::sleep(Duration::from_millis(100));
                    continue;
                };
                if open.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                    open.fetch_sub(1, Ordering::SeqCst);
                    continue;
                }
                let (found, root, counted) = (found.clone(), root.clone(), Arc::clone(&open));
                // Browsers open several connections at once, some idle.
                let served =
                    thread::Builder::new()
                        .name("web-connection".into())
                        .spawn(move || {
                            if let Ok(Some(ws)) = accept(stream, &root) {
                                // With too many browsers waiting, this one is closed.
                                let _ = found.try_send(Incoming::WebSocket(ws));
                            }
                            counted.fetch_sub(1, Ordering::SeqCst);
                        });
                if served.is_err() {
                    open.fetch_sub(1, Ordering::SeqCst);
                }
            }
        };
        // As `thread::spawn` does, with a name.
        thread::Builder::new()
            .name("web-accept".into())
            .spawn(accepting)
            .expect("failed to spawn thread");
        Ok(Self { links, found: kept })
    }

    /// Also accepts browsers over WebTransport on `addr` (UDP), from pages
    /// of `origins`, with the certificates of `schedule`.
    #[cfg(all(feature = "webtransport", not(target_arch = "wasm32")))]
    pub(super) fn add_webtransport(
        &self,
        addr: std::net::SocketAddr,
        schedule: super::certs::Schedule,
        origins: Vec<String>,
    ) -> io::Result<()> {
        let found = self.found.clone();
        super::wt::start(addr, schedule, origins, move |stream| {
            // With too many browsers waiting, this one is closed.
            let _ = found.try_send(Incoming::WebTransport(stream));
        })
    }

    /// Establishes secure links with browsers as a sender, each in a thread
    /// of its own, and hands over those established: a browser whose user is
    /// still typing a pairing code holds up no other, and a device already
    /// paired connects at once. Failed attempts, such as a wrong pairing code
    /// or a browser that says nothing, are reported and the next one is
    /// awaited: the page retries by itself, and no single browser can stop
    /// the sender.
    ///
    /// The thread that hands links over runs until the process ends.
    pub fn serve(
        self,
        identity: Identity,
        trust: Arc<Mutex<TrustStore>>,
        pairing: TerminalPairing,
    ) -> mpsc::Receiver<SecureLink> {
        let (done, established) = mpsc::channel();
        let incoming = self.links;
        let serving = move || {
            let identity = Arc::new(identity);
            let name = host_name();
            // A page that keeps trying is reported once per kind of failure.
            let reported = Arc::new(Mutex::new(String::new()));
            let busy = Arc::new(AtomicUsize::new(0));
            while let Ok(link) = incoming.recv() {
                // More handshakes than this at once are closed; their pages
                // try again.
                if busy.fetch_add(1, Ordering::SeqCst) >= MAX_HANDSHAKES {
                    busy.fetch_sub(1, Ordering::SeqCst);
                    continue;
                }
                let (identity, trust, done) =
                    (Arc::clone(&identity), Arc::clone(&trust), done.clone());
                let (reported, counted, name) =
                    (Arc::clone(&reported), Arc::clone(&busy), name.clone());
                let mut pairing = pairing.clone();
                let spawned = thread::Builder::new()
                    .name("handshake".into())
                    .spawn(move || {
                        let local_end = LocalEnd {
                            side: Side::Sender,
                            identity: &identity,
                            name: &name,
                        };
                        let established = match link {
                            Incoming::WebSocket(ws) => {
                                super::ws::establish(ws, &local_end, &trust, &mut pairing)
                            }
                            #[cfg(all(feature = "webtransport", not(target_arch = "wasm32")))]
                            Incoming::WebTransport(stream) => {
                                super::wt::establish(stream, &local_end, &trust, &mut pairing)
                            }
                        };
                        counted.fetch_sub(1, Ordering::SeqCst);
                        match established {
                            Ok(link) => {
                                let _ = done.send(link);
                            }
                            Err(e) => report(&e, &reported),
                        }
                    });
                if spawned.is_err() {
                    busy.fetch_sub(1, Ordering::SeqCst);
                }
            }
        };
        // As `thread::spawn` does, with a name.
        thread::Builder::new()
            .name("web-links".into())
            .spawn(serving)
            .expect("failed to spawn thread");
        established
    }
}

/// Reports a failed attempt, once per kind of failure in a row.
fn report(error: &io::Error, reported: &Mutex<String>) {
    let text = error.to_string();
    let kind: String = text.chars().filter(|c| !c.is_ascii_digit()).collect();
    if let Ok(mut last) = reported.lock() {
        if *last != kind {
            eprintln!("{text}; waiting for a browser to try again");
            *last = kind;
        }
    }
}

/// Fails with instructions if `root` holds no built web receiver.
pub(super) fn check_root(root: &Path) -> io::Result<()> {
    if root.join("index.html").is_file() {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!(
            "no web receiver in {}. Build it once, from the repository, with:\n  \
             rustup target add wasm32-unknown-unknown\n  \
             cargo install wasm-bindgen-cli --version 0.2.130 --locked\n  \
             scripts/build-web.sh",
            root.display()
        ),
    ))
}

/// Where the web receiver is looked for when no directory is given: next to
/// the program, then in the source tree.
pub fn default_root() -> PathBuf {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join("web")));
    match beside {
        Some(dir) if dir.join("index.html").is_file() => dir,
        _ => PathBuf::from("crates/vitral-web/dist"),
    }
}
