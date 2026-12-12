// SPDX-License-Identifier: AGPL-3.0-only
//! A sender's links: to a receiver it connects to, or to browsers that
//! open the page it serves.

use std::io::{self};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use crate::identity::{default_dir, Identity, TrustStore};
use crate::secure::{host_name, SecureLink, Side, TerminalPairing};

use super::announce::announce;
use super::server::{default_root, Server};

fn identity_dir(dir: Option<PathBuf>) -> io::Result<PathBuf> {
    dir.or_else(default_dir).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "no directory for the device identity; use --identity-dir",
        )
    })
}

/// How a sender reaches its receiver.
enum Reach {
    Connect(String),
    /// Browsers, before the first link is asked for.
    Web(Server),
    /// Browsers, whose links are established as they come.
    Serving(mpsc::Receiver<SecureLink>),
}

/// Opens a sender's links, as many times as needed: a sender that outlives
/// its receiver opens a new link when the receiver comes back.
pub struct Links {
    reach: Reach,
    identity: Identity,
    trust: Arc<Mutex<TrustStore>>,
}

impl Links {
    /// Links to the receiver at `connect`, or, if `web` is given, to
    /// browsers that open the web receiver served on that address. `page`
    /// is where browsers get the page from: the address of a published page
    /// ([`super::DEFAULT_PAGE`]), or [`super::LOCAL_PAGE`] for the one this
    /// sender serves. `program` names the caller in messages.
    pub fn new(
        program: &str,
        connect: &str,
        web: Option<&str>,
        root: Option<PathBuf>,
        dir: Option<PathBuf>,
        page: &str,
    ) -> io::Result<Self> {
        let dir = identity_dir(dir)?;
        let identity = Identity::load_or_create(&dir)?;
        let trust = Arc::new(Mutex::new(TrustStore::open(&dir)?));
        let reach = match web {
            None => Reach::Connect(connect.to_owned()),
            Some(addr) => {
                let server = Server::start(addr, &root.unwrap_or_else(default_root))?;
                announce(program, &server, addr, page, &dir)?;
                Reach::Web(server)
            }
        };
        Ok(Self {
            reach,
            identity,
            trust,
        })
    }

    /// Opens the next link, pairing first if needed. Browsers are paired
    /// as `pairing` says, the first time it is given.
    pub fn next(&mut self, pairing: &TerminalPairing) -> io::Result<SecureLink> {
        let reach = std::mem::replace(&mut self.reach, Reach::Connect(String::new()));
        self.reach = match reach {
            Reach::Web(server) => Reach::Serving(server.serve(
                self.identity.clone(),
                Arc::clone(&self.trust),
                pairing.clone(),
            )),
            other => other,
        };
        match &self.reach {
            Reach::Serving(links) => links
                .recv()
                .map_err(|_| io::Error::other("the web server stopped")),
            Reach::Connect(addr) => {
                let mut trust = self
                    .trust
                    .lock()
                    .map_err(|_| io::Error::other("the trust store is unusable"))?;
                crate::secure::establish(
                    connect_first(addr)?,
                    Side::Sender,
                    &self.identity,
                    &mut trust,
                    &mut pairing.clone(),
                    &host_name(),
                )
            }
            Reach::Web(_) => Err(io::Error::other("the web server did not start")),
        }
    }

    /// True when links come from browsers rather than from a receiver this
    /// sender connects to.
    pub fn is_web(&self) -> bool {
        matches!(self.reach, Reach::Web(_) | Reach::Serving(_))
    }

    /// The paired devices, shared with the links being opened: a device
    /// forgotten there must pair again to connect.
    pub fn trust(&self) -> Arc<Mutex<TrustStore>> {
        Arc::clone(&self.trust)
    }
}

/// Opens a sender's link: connects to the receiver at `connect`, or, if
/// `web` is given, serves the web receiver on that address and waits for a
/// browser that opens `page` (see [`Links::new`]). `program` names the
/// caller in messages.
pub fn sender_link(
    program: &str,
    connect: &str,
    web: Option<&str>,
    root: Option<PathBuf>,
    dir: Option<PathBuf>,
    page: &str,
    pairing: &TerminalPairing,
) -> io::Result<SecureLink> {
    Links::new(program, connect, web, root, dir, page)?.next(pairing)
}

/// How long a receiver named among others may take to answer before the
/// next is tried.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// Connects to the receiver at `list`: one address, or several separated
/// by commas, tried in order, the first that answers taken. A receiver
/// linked by a USB cable and on the network too is named by both, the
/// cable's first (docs/usb.md).
fn connect_first(list: &str) -> io::Result<TcpStream> {
    let addrs: Vec<&str> = list
        .split(',')
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .collect();
    if addrs.len() <= 1 {
        return TcpStream::connect(list.trim());
    }
    let mut last = io::Error::new(io::ErrorKind::NotFound, "no receiver address");
    for addr in addrs {
        let resolved = match addr.to_socket_addrs() {
            Ok(resolved) => resolved,
            Err(e) => {
                last = e;
                continue;
            }
        };
        for at in resolved {
            match TcpStream::connect_timeout(&at, CONNECT_TIMEOUT) {
                Ok(stream) => return Ok(stream),
                Err(e) => last = e,
            }
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn the_first_receiver_that_answers_is_taken() {
        let open = TcpListener::bind("127.0.0.1:0").unwrap();
        let also = TcpListener::bind("127.0.0.1:0").unwrap();
        // A port nobody listens on any longer: refused at once.
        let closed = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let (open_at, also_at) = (open.local_addr().unwrap(), also.local_addr().unwrap());
        let stream = connect_first(&format!("{closed}, {open_at},{also_at}")).unwrap();
        assert_eq!(stream.peer_addr().unwrap(), open_at);
        let stream = connect_first(&format!("{also_at},{open_at}")).unwrap();
        assert_eq!(stream.peer_addr().unwrap(), also_at);
        assert!(connect_first(&format!("{closed},not an address")).is_err());
        // One address, as before.
        let stream = connect_first(&open_at.to_string()).unwrap();
        assert_eq!(stream.peer_addr().unwrap(), open_at);
    }
}
