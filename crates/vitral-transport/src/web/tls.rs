// SPDX-License-Identifier: AGPL-3.0-only
//! The TLS of WebTransport links (spec section 3.3): TLS 1.3 only, whose key
//! exchange is the hybrid X25519MLKEM768 wherever the browser offers it, as
//! current browsers do, and X25519 otherwise.
//!
//! The link inside is post-quantum on its own (spec section 3.1); with the
//! hybrid group the TLS around it is too, so that a recording of the QUIC
//! packets does not even show which link they carry. The groups come from
//! aws-lc-rs, rustls' provider that has them.

use std::io;
use std::sync::Arc;

use wtransport::tls::rustls::crypto::{aws_lc_rs, CryptoProvider};
use wtransport::tls::rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use wtransport::tls::rustls::{self, version, ServerConfig};
use wtransport::tls::WEBTRANSPORT_ALPN;
use wtransport::Identity;

use super::bad;

/// The key exchanges the sender accepts, the one it prefers first: of
/// those a browser sends a share for, rustls takes the first in this list.
pub(super) fn provider() -> CryptoProvider {
    use aws_lc_rs::kx_group::{SECP256R1, X25519, X25519MLKEM768};
    CryptoProvider {
        kx_groups: vec![X25519MLKEM768, X25519, SECP256R1],
        ..aws_lc_rs::default_provider()
    }
}

/// The TLS configuration of the WebTransport server, presenting `identity`.
pub(super) fn server(identity: &Identity) -> io::Result<ServerConfig> {
    let chain = identity.certificate_chain().as_slice().iter();
    let certificates = chain
        .map(|c| CertificateDer::from(c.der().to_vec()))
        .collect();
    let key = PrivatePkcs8KeyDer::from(identity.private_key().secret_der().to_vec());
    let mut config = ServerConfig::builder_with_provider(Arc::new(provider()))
        .with_protocol_versions(&[&version::TLS13])
        .map_err(|e| tls_error(&e))?
        .with_no_client_auth()
        .with_single_cert(certificates, PrivateKeyDer::Pkcs8(key))
        .map_err(|e| tls_error(&e))?;
    config.alpn_protocols = vec![WEBTRANSPORT_ALPN.to_vec()];
    Ok(config)
}

fn tls_error(e: &rustls::Error) -> io::Error {
    bad(&format!("TLS: {e}"))
}

#[cfg(test)]
mod tests;
