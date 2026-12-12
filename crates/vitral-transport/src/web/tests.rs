// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of the web link: the HTTP side, WebSocket framing and a browser
//! pairing over it.

use std::io::{BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use super::http::{accept_key, file_for, local_host, read_request, MAX_REQUEST};
use super::server::check_root;
use super::ws::read_message;
use super::*;
use crate::identity::{Identity, TrustStore};
use crate::secure::{LocalEnd, Side, PREAMBLE};

#[test]
fn accept_keys_follow_rfc_6455() {
    // The example of RFC 6455, section 1.3.
    assert_eq!(
        accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
        "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
    );
}

#[test]
fn only_plain_files_of_the_root_are_served() {
    let root = Path::new("/srv/web");
    assert_eq!(
        file_for(root, "/").map(|(p, _)| p),
        Some(root.join("index.html"))
    );
    assert_eq!(
        file_for(root, "/vitral_web_bg.wasm?v=1").map(|(_, k)| k),
        Some("application/wasm")
    );
    // The page's description as an app, to keep on a home screen.
    assert_eq!(
        file_for(root, "/manifest.webmanifest").map(|(_, k)| k),
        Some("application/manifest+json")
    );
    for bad in [
        "/../secret.html",
        "/a/b.js",
        "/.hidden.js",
        "/run.sh",
        "/%2e%2e.js",
    ] {
        assert_eq!(file_for(root, bad), None, "{bad}");
    }
}

/// A minimal browser: masked binary frames over an upgraded connection.
struct Client(TcpStream);

impl Client {
    fn connect(addr: &str, origin: &str) -> io::Result<(Self, String)> {
        let mut stream = TcpStream::connect(addr)?;
        write!(
            stream,
            "GET /link HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nOrigin: {origin}\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        )?;
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte)? == 1 {
            head.push(byte[0]);
        }
        Ok((Self(stream), String::from_utf8_lossy(&head).into_owned()))
    }

    fn send(&mut self, payload: &[u8]) -> io::Result<()> {
        // Two fragments, to exercise reassembly.
        let (a, b) = payload.split_at(payload.len() / 2);
        for (first, part) in [(true, a), (false, b)] {
            let opcode = if first { 0x2 } else { 0x0 };
            let fin = if first { 0 } else { 0x80 };
            let mut frame = vec![fin | opcode];
            match part.len() {
                n if n < 126 => frame.push(0x80 | n as u8),
                n => {
                    frame.push(0x80 | 126);
                    frame.extend_from_slice(&(n as u16).to_be_bytes());
                }
            }
            let mask = [1u8, 2, 3, 4];
            frame.extend_from_slice(&mask);
            frame.extend(part.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
            self.0.write_all(&frame)?;
        }
        Ok(())
    }

    fn recv(&mut self) -> io::Result<Vec<u8>> {
        let mut head = [0u8; 2];
        self.0.read_exact(&mut head)?;
        let len = match head[1] & 0x7f {
            126 => {
                let mut b = [0u8; 2];
                self.0.read_exact(&mut b)?;
                usize::from(u16::from_be_bytes(b))
            }
            n => usize::from(n),
        };
        let mut payload = vec![0u8; len];
        self.0.read_exact(&mut payload)?;
        Ok(payload)
    }
}

#[test]
fn a_browser_pairs_and_receives_messages_over_websocket() {
    use crate::handshake::{Handshake, Status};
    use crate::MessageWriter;
    use vitral_proto::Message;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let root = std::env::temp_dir();
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let ws = accept(stream, &root).unwrap().expect("an upgrade");
        let local_end = LocalEnd {
            side: Side::Sender,
            identity: &Identity::generate().unwrap(),
            name: "pc",
        };
        let mut link = establish(
            ws,
            &local_end,
            &std::sync::Mutex::new(TrustStore::in_memory()),
            &mut crate::testing::Code("424242"),
        )
        .unwrap();
        // The address of this side the browser reached.
        assert_eq!(link.local, Some([127, 0, 0, 1].into()));
        let msg = Message::CursorShape {
            name: "pointer".into(),
        };
        link.writer.send(&msg).unwrap();
        link.writer.flush().unwrap();
        msg
    });

    // The browser side, driven by the same state machine as in WebAssembly.
    let (mut client, head) = Client::connect(&addr, &format!("http://{addr}")).unwrap();
    assert!(head.starts_with("HTTP/1.1 101"), "{head}");
    client.send(&PREAMBLE).unwrap();
    assert_eq!(client.recv().unwrap(), PREAMBLE);
    let trust = TrustStore::in_memory();
    let id = Identity::generate().unwrap();
    let mut hs = Handshake::new(Side::Receiver, &id, "browser", Some("424242".into())).unwrap();
    let mut first = true;
    loop {
        let record = client.recv().unwrap();
        if std::mem::take(&mut first) {
            // The first Noise message carries the sender's ML-KEM key.
            let carries = 32 + crate::kem::ENCAPSULATION_KEY_LEN + 16;
            assert_eq!(record.len(), carries);
        }
        let status = hs.receive(&record, &trust).unwrap();
        for out in hs.take_output() {
            client.send(&out).unwrap();
        }
        if status == Status::Established {
            break;
        }
    }
    let (mut session, peer, _) = hs.finish().unwrap();
    assert!(peer.paired_now);
    let expected = server.join().unwrap();
    loop {
        session.opener.push(&client.recv().unwrap()).unwrap();
        if let Some(msg) = session.opener.next_message().unwrap() {
            assert_eq!(msg, expected);
            break;
        }
    }
}

fn masked(first: u8, len: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut frame = vec![first];
    frame.extend_from_slice(len);
    frame[1] |= 0x80;
    frame.extend_from_slice(&[0; 4]);
    frame.extend_from_slice(payload);
    frame
}

#[test]
fn frame_lengths_from_the_peer_never_allocate_beyond_a_record() {
    let read = |bytes: &[u8]| read_message(&mut io::Cursor::new(bytes.to_vec()));
    // A whole message, and one in two fragments around a ping.
    assert_eq!(read(&masked(0x82, &[3], b"abc")).unwrap().unwrap(), b"abc");
    let mut parts = masked(0x02, &[1], b"a");
    parts.extend(masked(0x89, &[0], b""));
    parts.extend(masked(0x80, &[2], b"bc"));
    assert_eq!(read(&parts).unwrap().unwrap(), b"abc");
    // After a fragment, a length close to the largest number must not
    // wrap around the limit.
    let mut huge = masked(0x02, &[1], b"a");
    huge.extend(masked(
        0x80,
        &[127, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
        b"",
    ));
    assert_eq!(read(&huge).unwrap_err().kind(), io::ErrorKind::InvalidData);
    let big = masked(0x82, &[127, 0, 0, 0, 0, 0, 1, 0, 0], b"");
    assert_eq!(read(&big).unwrap_err().kind(), io::ErrorKind::InvalidData);
    // Two fragments that together exceed a record.
    let mut two = masked(0x02, &[126, 0xff, 0xff], &[0; 0xffff]);
    two.extend(masked(0x80, &[1], b"a"));
    assert_eq!(read(&two).unwrap_err().kind(), io::ErrorKind::InvalidData);
    // Control frames are short and whole; fragments come in order.
    for bad in [
        masked(0x89, &[126, 0, 126], &[0; 126]),
        masked(0x09, &[0], b""),
        masked(0x80, &[1], b"a"),
        [masked(0x02, &[1], b"a"), masked(0x82, &[1], b"b")].concat(),
        masked(0x81, &[1], b"a"),
        masked(0xc2, &[1], b"a"),
        vec![0x82, 1, b'a'],
    ] {
        assert_eq!(read(&bad).unwrap_err().kind(), io::ErrorKind::InvalidData);
    }
    // An infinite stream of zero-byte fragments or pings must not spin forever.
    let mut flood = masked(0x02, &[0], b"");
    for _ in 0..70 {
        flood.extend(masked(0x00, &[0], b""));
    }
    flood.extend(masked(0x80, &[0], b""));
    assert_eq!(read(&flood).unwrap_err().kind(), io::ErrorKind::InvalidData);
    let mut pings = Vec::new();
    for _ in 0..70 {
        pings.extend(masked(0x89, &[0], b""));
    }
    assert_eq!(read(&pings).unwrap_err().kind(), io::ErrorKind::InvalidData);
    assert_eq!(read(&masked(0x88, &[0], b"")).unwrap(), None);
    assert_eq!(read(&[]).unwrap(), None);
}

#[test]
fn only_local_names_reach_the_server() {
    for local in [
        "192.168.1.20:7421",
        "127.0.0.1",
        "[::1]:7421",
        "[fe80::1]",
        "localhost:7421",
        "laptop:7421",
        "Laptop.local:7421",
    ] {
        assert!(local_host(local), "{local}");
    }
    for other in [
        "",
        "evil.example:7421",
        "192.168.1.20.evil.example",
        "local",
        "evil.local.example",
        "a b",
        "[::1",
        "[::1]; script-src 'unsafe-inline'",
        "[::1]:",
        "[::1]:abc",
        "[127.0.0.1]:7421",
        "localhost:",
        "exa_mple",
    ] {
        assert_eq!(local_host(other), other == "local", "{other}");
    }
}

#[test]
fn a_name_from_the_internet_is_refused_whatever_its_origin() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        accept(stream, &std::env::temp_dir()).unwrap().is_none()
    });
    // A page whose own name points at this server: origin and host agree.
    let mut stream = TcpStream::connect(&addr).unwrap();
    write!(
        stream,
        "GET /link HTTP/1.1\r\nHost: evil.example\r\nUpgrade: websocket\r\nOrigin: http://evil.example\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
    )
    .unwrap();
    let mut head = String::new();
    stream.read_to_string(&mut head).unwrap();
    assert!(head.starts_with("HTTP/1.1 403"), "{head}");
    assert!(server.join().unwrap());
}

#[test]
fn the_page_learns_whether_it_came_over_a_usb_link() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        accept(stream, &std::env::temp_dir()).unwrap().is_none()
    });
    let mut stream = TcpStream::connect(&addr).unwrap();
    write!(stream, "GET /via HTTP/1.1\r\nHost: {addr}\r\n\r\n").unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    // The loopback is no cable.
    assert!(answer.ends_with("\r\n\r\nnetwork"), "{answer}");
    assert!(server.join().unwrap());
}

#[test]
fn a_slow_request_is_given_up() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (stream, _) = listener.accept().unwrap();
    client.write_all(b"GET / HTTP/1.1\r\n").unwrap();
    let deadline = Instant::now() + Duration::from_millis(50);
    let mut reader = BufReader::new(Timed::new(stream, Some(deadline)));
    let err = read_request(&mut reader).err().unwrap();
    assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    // And a head that never ends is cut at the limit.
    let endless = vec![b'a'; MAX_REQUEST + 100];
    let err = read_request(&mut io::Cursor::new(endless)).err().unwrap();
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn other_sites_cannot_open_a_link() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        accept(stream, Path::new("/nonexistent")).unwrap().is_none()
    });
    let (_, head) = Client::connect(&addr, "http://evil.example").unwrap();
    assert!(head.starts_with("HTTP/1.1 403"), "{head}");
    assert!(server.join().unwrap());
}

#[test]
fn a_missing_web_receiver_is_reported_before_listening() {
    let err = check_root(Path::new("/nonexistent")).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::NotFound);
    assert!(err.to_string().contains("scripts/build-web.sh"));
}
