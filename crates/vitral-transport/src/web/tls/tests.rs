// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`]: which key exchange a TLS handshake with the sender
//! ends with, in memory.

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls13_signature, SupportedKxGroup};
use rustls::pki_types::{ServerName, UnixTime};
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, NamedGroup, ServerConnection,
    SignatureScheme,
};

use super::*;
use crate::web::certs::{now, Schedule};

/// Accepts the sender's certificate, as the fingerprint in its address
/// would; still checks its signature of the handshake.
#[derive(Debug)]
struct Pinned;

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("TLS 1.2".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let algorithms = provider().signature_verification_algorithms;
        verify_tls13_signature(message, cert, dss, &algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// The sender's TLS configuration, with a certificate of its schedule.
fn sender() -> ServerConfig {
    let dir = std::env::temp_dir().join(format!(
        "vitral-tls-test-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let schedule = Schedule::load_or_create(&dir, now()).unwrap();
    let identity = schedule.current(now()).unwrap().tls_identity().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    server(&identity).unwrap()
}

/// A TLS 1.3 handshake, in memory, of a client that offers `groups` in
/// that order with `server`: the group they end with.
fn negotiated(server: ServerConfig, groups: Vec<&'static dyn SupportedKxGroup>) -> NamedGroup {
    let client_provider = CryptoProvider {
        kx_groups: groups,
        ..aws_lc_rs::default_provider()
    };
    let mut client = ClientConfig::builder_with_provider(Arc::new(client_provider))
        .with_protocol_versions(&[&version::TLS13])
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Pinned))
        .with_no_client_auth();
    client.alpn_protocols = vec![WEBTRANSPORT_ALPN.to_vec()];
    let name = ServerName::try_from("localhost").unwrap();
    let mut client = ClientConnection::new(Arc::new(client), name).unwrap();
    let mut server = ServerConnection::new(Arc::new(server)).unwrap();
    for _ in 0..10 {
        let mut wire = Vec::new();
        while client.wants_write() {
            client.write_tls(&mut wire).unwrap();
        }
        server.read_tls(&mut wire.as_slice()).unwrap();
        server.process_new_packets().unwrap();
        let mut wire = Vec::new();
        while server.wants_write() {
            server.write_tls(&mut wire).unwrap();
        }
        client.read_tls(&mut wire.as_slice()).unwrap();
        client.process_new_packets().unwrap();
        if !client.is_handshaking() && !server.is_handshaking() {
            break;
        }
    }
    assert!(!server.is_handshaking(), "the handshake did not end");
    server.negotiated_key_exchange_group().unwrap().name()
}

#[test]
fn the_hybrid_group_is_taken_where_the_browser_offers_it() {
    use aws_lc_rs::kx_group::{SECP256R1, X25519, X25519MLKEM768};
    // As browsers offer: the hybrid first, with a share for X25519 too.
    let browser = vec![X25519MLKEM768, X25519, SECP256R1];
    assert_eq!(negotiated(sender(), browser), NamedGroup::X25519MLKEM768);
    // A client that offers the hybrid only is served.
    assert_eq!(
        negotiated(sender(), vec![X25519MLKEM768]),
        NamedGroup::X25519MLKEM768
    );
    // A client without it still connects, classically.
    assert_eq!(negotiated(sender(), vec![X25519]), NamedGroup::X25519);
    assert_eq!(negotiated(sender(), vec![SECP256R1]), NamedGroup::secp256r1);
}

#[test]
fn the_sender_speaks_tls_1_3_only_with_the_webtransport_alpn() {
    let config = sender();
    assert_eq!(config.alpn_protocols, [WEBTRANSPORT_ALPN.to_vec()]);
    let groups: Vec<_> = provider().kx_groups.iter().map(|g| g.name()).collect();
    assert_eq!(groups[0], NamedGroup::X25519MLKEM768);
}
