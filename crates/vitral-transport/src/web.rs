// SPDX-License-Identifier: AGPL-3.0-only
//! Secure links over WebSocket (spec section 3.2), so that a web browser can
//! be a receiver.
//!
//! A sender listens on a TCP port. Plain HTTP requests get the files of the
//! web receiver; a WebSocket upgrade from the same origin becomes a secure
//! link. Each binary WebSocket message carries exactly one record of the
//! secure link, and the first message in each direction is the preamble.
//!
//! Only what a browser needs is implemented: binary messages, fragmentation
//! and closing. The server never masks; client frames must be masked.

mod announce;
#[cfg(all(feature = "webtransport", not(target_arch = "wasm32")))]
mod certs;
mod http;
mod links;
#[cfg(all(feature = "webtransport", not(target_arch = "wasm32")))]
mod page;
#[cfg(all(feature = "webtransport", not(target_arch = "wasm32")))]
mod quic;
mod server;
#[cfg(all(feature = "webtransport", not(target_arch = "wasm32")))]
mod tls;
mod ws;
#[cfg(all(feature = "webtransport", not(target_arch = "wasm32")))]
mod wt;

use std::io::{self, BufReader};
use std::net::TcpStream;

use crate::secure::Timed;

pub use http::accept;
pub use links::{sender_link, Links};
pub use server::{default_root, Server};
pub use ws::establish;

/// Where the receiver page is published on the project's website
/// (docs/browser-link.md). Senders use [`LOCAL_PAGE`] unless told
/// otherwise.
pub const DEFAULT_PAGE: &str = "https://vitral.sh/receiver/";
/// Instead of a page's address: the page the sender serves itself.
pub const LOCAL_PAGE: &str = "local";

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("web link: {what}"))
}

/// A WebSocket connection accepted from a browser.
pub struct WebSocket {
    stream: TcpStream,
    /// The reading side, with whatever arrived after the request.
    reader: BufReader<Timed>,
}

#[cfg(test)]
mod tests;
