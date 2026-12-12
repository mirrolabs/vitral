// SPDX-License-Identifier: AGPL-3.0-only
//! The HTTP side: requests, the receiver page's files and their security
//! headers, and the WebSocket upgrade.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sha1::{Digest, Sha1};

use crate::secure::{Timed, WRITE_TIMEOUT};

use super::{bad, WebSocket};

/// Longest HTTP request head accepted, in bytes.
pub(super) const MAX_REQUEST: usize = 16 * 1024;
/// How long a browser may take to send its whole request, and then the
/// preamble of the secure link.
pub(super) const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const WEBSOCKET_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// The parts of an HTTP request this server looks at.
pub(super) struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Reads a request head, at most [`MAX_REQUEST`] bytes of it.
pub(super) fn read_request(stream: &mut impl BufRead) -> io::Result<Request> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let left = (MAX_REQUEST - head.len()) as u64;
        if left == 0 {
            return Err(bad("request too large"));
        }
        if stream.by_ref().take(left).read_until(b'\n', &mut head)? == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "no request"));
        }
    }
    let text = String::from_utf8_lossy(&head);
    let mut lines = text.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let method = first.next().unwrap_or("").to_owned();
    let path = first.next().unwrap_or("").to_owned();
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_owned(), v.trim().to_owned()))
        .collect();
    Ok(Request {
        method,
        path,
        headers,
    })
}

/// True if `host`, a request's `Host` header, names this server the way a
/// person reaches it: by address, or by a name that only the local network
/// can give (`localhost`, a name without dots, or one under `.local`).
///
/// Any other name is refused. A page on the internet can point a name of its
/// own at this server's address, and the browser would then let that page
/// talk to it as if it were the receiver page; such a name always has dots
/// and a public ending.
pub(super) fn local_host(host: &str) -> bool {
    let valid_port = |port: &str| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit());
    let name = match host.strip_prefix('[') {
        // An IPv6 address in brackets, optionally followed only by `:port`.
        // Rejecting arbitrary trailing text prevents CSP directive injection.
        Some(v6) => {
            let Some((address, rest)) = v6.split_once(']') else {
                return false;
            };
            if !rest.is_empty() && !rest.strip_prefix(':').is_some_and(valid_port) {
                return false;
            }
            return address.parse::<IpAddr>().is_ok_and(|ip| ip.is_ipv6());
        }
        None => match host.rsplit_once(':') {
            Some((name, port)) if valid_port(port) => name,
            Some(_) => return false,
            None => host,
        },
    };
    if name.parse::<IpAddr>().is_ok() {
        return true;
    }
    let plain = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
    let name = name.to_ascii_lowercase();
    plain && (!name.contains('.') || name.ends_with(".local"))
}

fn respond(
    stream: &mut TcpStream,
    status: &str,
    headers: &[(&str, String)],
    body: &[u8],
) -> io::Result<()> {
    let mut out = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (name, value) in headers {
        out.push_str(&format!("{name}: {value}\r\n"));
    }
    out.push_str("\r\n");
    stream.write_all(out.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

/// The file of `root` that `path` names: `/` is `index.html`, and only plain
/// file names directly inside `root` are served.
pub(super) fn file_for(root: &Path, path: &str) -> Option<(PathBuf, &'static str)> {
    let name = path.split(['?', '#']).next()?.trim_start_matches('/');
    let name = if name.is_empty() { "index.html" } else { name };
    let plain = name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.');
    if !plain || name.starts_with('.') {
        return None;
    }
    let kind = match name.rsplit_once('.')?.1 {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "wasm" => "application/wasm",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "webmanifest" => "application/manifest+json",
        _ => return None,
    };
    Some((root.join(name), kind))
}

/// The path that answers `usb` to a request that came over a USB link,
/// `network` to others.
pub(super) const VIA: &str = "/via";

/// True if `stream` reached this computer over a USB link.
#[cfg(not(target_arch = "wasm32"))]
fn over_usb(stream: &TcpStream) -> bool {
    stream
        .local_addr()
        .is_ok_and(|a| crate::usb::is_usb(a.ip()))
}

#[cfg(target_arch = "wasm32")]
fn over_usb(_: &TcpStream) -> bool {
    false
}

/// The value of `Sec-WebSocket-Accept` for a client's key.
pub(super) fn accept_key(key: &str) -> String {
    let digest = Sha1::digest(format!("{key}{WEBSOCKET_GUID}").as_bytes());
    crate::base64::base64(&digest)
}

/// Answers one HTTP request on `stream`: a WebSocket upgrade from the page's
/// own origin is accepted and returned; a request for a file of `root` is
/// served, and `None` is returned.
pub fn accept(stream: TcpStream, root: &Path) -> io::Result<Option<WebSocket>> {
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
    let deadline = Instant::now() + REQUEST_TIMEOUT;
    let mut reader = BufReader::new(Timed::new(stream.try_clone()?, Some(deadline)));
    let mut stream = stream;
    let request = read_request(&mut reader)?;
    let host = request.header("Host").unwrap_or("").to_owned();
    if !local_host(&host) {
        let body = b"Open this page with the computer's address, not a name.\n";
        respond(&mut stream, "403 Forbidden", &[], body)?;
        return Ok(None);
    }
    let upgrade = request
        .header("Upgrade")
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
    if upgrade {
        // Only the page this server sent may connect: a page from another
        // site, open in the same browser, must not reach the sender.
        let origin = request.header("Origin").unwrap_or("");
        let same_origin = origin
            .strip_prefix("http://")
            .or_else(|| origin.strip_prefix("https://"))
            .is_some_and(|o| o.eq_ignore_ascii_case(&host));
        let key = request.header("Sec-WebSocket-Key").map(str::to_owned);
        let (true, Some(key), "GET") = (same_origin, key, request.method.as_str()) else {
            respond(&mut stream, "403 Forbidden", &[], b"")?;
            return Ok(None);
        };
        let head = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
            accept_key(&key)
        );
        stream.write_all(head.as_bytes())?;
        stream.flush()?;
        stream.set_nodelay(true)?;
        // The deadline now covers the preamble of the secure link.
        return Ok(Some(WebSocket { stream, reader }));
    }
    if request.method != "GET" && request.method != "HEAD" {
        respond(&mut stream, "405 Method Not Allowed", &[], b"")?;
        return Ok(None);
    }
    // Whether the page came over a USB cable, for it to say so (docs/usb.md).
    if request.path.split(['?', '#']).next() == Some(VIA) {
        let body: &[u8] = if over_usb(&stream) {
            b"usb"
        } else {
            b"network"
        };
        let headers = [
            ("Content-Type", "text/plain; charset=utf-8".to_owned()),
            ("Cache-Control", "no-store".to_owned()),
        ];
        respond(&mut stream, "200 OK", &headers, body)?;
        return Ok(None);
    }
    let Some((path, kind)) = file_for(root, &request.path) else {
        respond(&mut stream, "404 Not Found", &[], b"")?;
        return Ok(None);
    };
    match std::fs::read(&path) {
        Ok(body) => {
            let policy = format!(
                "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; connect-src 'self' ws://{host}; img-src 'self' data:; frame-ancestors 'none'"
            );
            let headers = [
                ("Content-Type", kind.to_owned()),
                ("Cache-Control", "no-store".to_owned()),
                ("X-Content-Type-Options", "nosniff".to_owned()),
                ("X-Frame-Options", "DENY".to_owned()),
                ("Content-Security-Policy", policy),
                ("Referrer-Policy", "no-referrer".to_owned()),
            ];
            let body = if request.method == "HEAD" {
                &[][..]
            } else {
                &body
            };
            respond(&mut stream, "200 OK", &headers, body)?;
        }
        Err(_) => respond(&mut stream, "404 Not Found", &[], b"")?,
    }
    Ok(None)
}
