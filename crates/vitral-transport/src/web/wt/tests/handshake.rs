// SPDX-License-Identifier: AGPL-3.0-only
//! A whole secure link over WebTransport, as a page opens one: the hybrid
//! handshake and pairing on the stream, then a message.

use std::path::PathBuf;

use wtransport::{RecvStream, SendStream};

use super::*;
use crate::handshake::{Handshake, Status};
use crate::identity::Identity;
use crate::secure::Side;
use crate::testing::Code;
use crate::MessageWriter;

/// The pairing code the page shows and the sender's user types.
const CODE: &str = "424242";

/// A WebTransport server on the loopback: its port, its certificate's
/// fingerprint, the streams pages open, and its directory, to remove.
fn server() -> (u16, [u8; 32], mpsc::Receiver<WtStream>, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "vitral-wt-handshake-{}-{:?}",
        std::process::id(),
        thread::current().id()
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
    (addr.port(), hash, streams, dir)
}

/// The page's stream: records with their length, after the preamble.
struct Page {
    /// Kept open: the session ends when they go.
    _endpoint: wtransport::Endpoint<wtransport::endpoint::endpoint_side::Client>,
    _connection: wtransport::Connection,
    send: SendStream,
    recv: RecvStream,
    pending: Vec<u8>,
}

impl Page {
    async fn open(port: u16, hash: [u8; 32], preamble: &[u8]) -> (Self, Vec<u8>) {
        // A browser that offers the hybrid key exchange only: the session
        // opens only if the sender's TLS takes it.
        use wtransport::tls::client::ServerHashVerification;
        use wtransport::tls::rustls::{self, crypto::aws_lc_rs};
        let provider = rustls::crypto::CryptoProvider {
            kx_groups: vec![aws_lc_rs::kx_group::X25519MLKEM768],
            ..aws_lc_rs::default_provider()
        };
        let verifier = ServerHashVerification::new([Sha256Digest::new(hash)]);
        let mut tls = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(provider))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(std::sync::Arc::new(verifier))
            .with_no_client_auth();
        tls.alpn_protocols = vec![wtransport::tls::WEBTRANSPORT_ALPN.to_vec()];
        let config = ClientConfig::builder()
            .with_bind_address(([127, 0, 0, 1], 0).into())
            .with_custom_tls(tls)
            .build();
        let endpoint = wtransport::Endpoint::client(config).unwrap();
        let options = ConnectOptions::builder(format!("https://127.0.0.1:{port}{PATH}"))
            .add_header("origin", ORIGIN)
            .build();
        let connection = endpoint.connect(options).await.unwrap();
        let (mut send, mut recv) = connection.open_bi().await.unwrap().await.unwrap();
        send.write_all(preamble).await.unwrap();
        let mut theirs = vec![0u8; PREAMBLE.len()];
        recv.read_exact(&mut theirs).await.unwrap();
        let page = Self {
            _endpoint: endpoint,
            _connection: connection,
            send,
            recv,
            pending: Vec::new(),
        };
        (page, theirs)
    }

    async fn send(&mut self, record: &[u8]) {
        let len = u16::try_from(record.len()).unwrap().to_le_bytes();
        self.send.write_all(&len).await.unwrap();
        self.send.write_all(record).await.unwrap();
    }

    async fn recv(&mut self) -> Vec<u8> {
        loop {
            if let [a, b, ..] = self.pending[..] {
                let len = usize::from(u16::from_le_bytes([a, b]));
                if self.pending.len() >= 2 + len {
                    let record = self.pending[2..2 + len].to_vec();
                    self.pending.drain(..2 + len);
                    return record;
                }
            }
            let mut buf = vec![0u8; 64 << 10];
            let n = self.recv.read(&mut buf).await.unwrap().expect("open");
            self.pending.extend_from_slice(&buf[..n]);
        }
    }
}

/// The page: pairs with the code, then returns the first message.
async fn page(port: u16, hash: [u8; 32]) -> Message {
    let (mut page, theirs) = Page::open(port, hash, &PREAMBLE).await;
    assert_eq!(theirs, PREAMBLE);
    let trust = TrustStore::in_memory();
    let id = Identity::generate().unwrap();
    let mut hs = Handshake::new(Side::Receiver, &id, "page", Some(CODE.into())).unwrap();
    loop {
        let status = hs.receive(&page.recv().await, &trust).unwrap();
        for out in hs.take_output() {
            page.send(&out).await;
        }
        if status == Status::Established {
            break;
        }
    }
    let (mut session, peer, _) = hs.finish().unwrap();
    assert!(peer.paired_now);
    loop {
        session.opener.push(&page.recv().await).unwrap();
        if let Some(msg) = session.opener.next_message().unwrap() {
            return msg;
        }
    }
}

fn on_a_runtime<T>(future: impl std::future::Future<Output = T>) -> T {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(future)
}

#[test]
fn a_page_pairs_and_receives_messages_over_webtransport() {
    let (port, hash, streams, dir) = server();
    let browser = thread::spawn(move || on_a_runtime(page(port, hash)));
    let stream = streams.recv_timeout(Duration::from_secs(10)).unwrap();
    let trust = Mutex::new(TrustStore::in_memory());
    let id = Identity::generate().unwrap();
    let local_end = LocalEnd {
        side: Side::Sender,
        identity: &id,
        name: "pc",
    };
    let mut link = establish(stream, &local_end, &trust, &mut Code(CODE)).unwrap();
    assert!(link.peer.paired_now);
    assert_eq!(link.peer.name, "page");
    let msg = Message::CursorShape {
        name: "pointer".into(),
    };
    link.writer.send(&msg).unwrap();
    link.writer.flush().unwrap();
    let desc = link.writer.describe().expect("webtransport describes QUIC");
    assert!(desc.contains("rx "), "{desc}");
    assert!(desc.contains("records ("), "{desc}");
    assert!(desc.contains("stream frames"), "{desc}");
    assert_eq!(browser.join().unwrap(), msg);
    let _ = std::fs::remove_dir_all(&dir);
}
