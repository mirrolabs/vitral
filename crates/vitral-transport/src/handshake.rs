// SPDX-License-Identifier: AGPL-3.0-only
//! The secure link without input or output (spec section 3.1).
//!
//! [`Handshake`] runs the Noise handshake, hybrid with ML-KEM-768
//! ([`crate::kem`]), the trust exchange and pairing as a state machine: the
//! caller feeds it the records it receives and sends the
//! records it produces, over any transport that carries records (a TCP
//! stream with length prefixes, WebSocket messages). [`Session`] then seals
//! and opens the records that carry Vitral messages. Nothing here blocks, so
//! the same code runs in native programs and in a web browser.

use std::io;
use std::sync::Arc;

use hmac::{Hmac, Mac};
use sha2::Sha256;
use snow::{HandshakeState, StatelessTransportState};
use spake2::{Ed25519Group, Identity as SpakeIdentity, Password, Spake2};
use zeroize::Zeroize;

use crate::identity::{clean_name, fingerprint, Identity, TrustStore};
use crate::kem::{self, KeyPair};
use crate::secure::{random_code, Peer, Side, PARAMS};

mod session;

pub use session::{Opener, Sealer, Session};

/// Largest record, in bytes.
pub const MAX_RECORD: usize = 65_535;
const TAG: usize = 16;
const MAX_PLAIN: usize = MAX_RECORD - TAG;

pub(crate) fn crypto(e: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("secure link: {e}"))
}

fn denied(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, what.to_owned())
}

/// What the application must do after feeding the handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Waiting for the peer's next record.
    Waiting,
    /// Receiver: the devices must pair; show this code to the user.
    ShowCode(String),
    /// Sender: the devices must pair; ask the user for the code the receiver
    /// shows and pass it to [`Handshake::enter_code`].
    NeedsCode,
    /// The link is ready: call [`Handshake::finish`].
    Established,
}

enum Stage {
    Noise(Box<HandshakeState>),
    /// Waiting for the peer's trust message.
    Trust,
    /// Sender waiting for the user to enter the code.
    Code,
    /// Waiting for the peer's SPAKE2 message.
    Spake(Spake2<Ed25519Group>),
    /// Waiting for the peer's proof of the pairing key.
    Proof(Vec<u8>),
    Done,
}

/// The handshake and pairing of one secure link, without input or output.
pub struct Handshake {
    side: Side,
    name: String,
    stage: Stage,
    output: Vec<Vec<u8>>,
    hash: Vec<u8>,
    remote: [u8; 32],
    trusted: bool,
    peer_name: String,
    paired_now: bool,
    /// True once this side sent its proof of the pairing code.
    code_tested: bool,
    /// Receiver: the code to show, as the caller chose it; random if `None`.
    preset: Option<String>,
    /// A SPAKE2 message that arrived before the user entered the code.
    early_spake: Option<Vec<u8>>,
    /// Sender: the ML-KEM key pair of this handshake, until the receiver's
    /// ciphertext arrives.
    kem: Option<KeyPair>,
    transport: Option<Arc<StatelessTransportState>>,
    send_nonce: u64,
    recv_nonce: u64,
}

impl Handshake {
    /// Starts a handshake. `name` is announced to the peer. A receiver shows
    /// `code` if given, otherwise a random one.
    pub fn new(
        side: Side,
        identity: &Identity,
        name: &str,
        code: Option<String>,
    ) -> io::Result<Self> {
        let builder = snow::Builder::new(PARAMS.parse().map_err(crypto)?)
            .local_private_key(&identity.private)
            .map_err(crypto)?;
        let hs = match side {
            Side::Sender => builder.build_initiator(),
            Side::Receiver => builder.build_responder(),
        }
        .map_err(crypto)?;
        let mut handshake = Self {
            side,
            name: name.to_owned(),
            stage: Stage::Noise(Box::new(hs)),
            output: Vec::new(),
            hash: Vec::new(),
            remote: [0; 32],
            trusted: false,
            peer_name: String::new(),
            paired_now: false,
            code_tested: false,
            preset: code,
            early_spake: None,
            kem: None,
            transport: None,
            send_nonce: 0,
            recv_nonce: 0,
        };
        // XXpsk3: -> e; <- e, ee, s, es; -> s, se, psk. The sender speaks
        // first, with a fresh ML-KEM key as the payload.
        if side == Side::Sender {
            let pair = KeyPair::generate()?;
            handshake.write_noise(&pair.public())?;
            handshake.kem = Some(pair);
        }
        Ok(handshake)
    }

    /// Records to send to the peer, in order.
    pub fn take_output(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.output)
    }

    /// The side of the peer: the opposite of this one.
    fn peer_side(&self) -> Side {
        match self.side {
            Side::Sender => Side::Receiver,
            Side::Receiver => Side::Sender,
        }
    }

    /// True once this side sent its proof of the pairing code. From then on
    /// the peer can tell whether the code it used was right: a link that
    /// fails after this has cost one guess of the code, however it fails.
    pub fn code_tested(&self) -> bool {
        self.code_tested
    }

    /// Sender: true once the user was asked for the pairing code.
    pub fn asked_code(&self) -> bool {
        matches!(self.stage, Stage::Code)
    }

    /// Receiver: true while it shows a code and waits for the sender's
    /// pairing message, which comes once the sender's user typed it.
    pub fn showing_code(&self) -> bool {
        self.side == Side::Receiver && matches!(self.stage, Stage::Spake(_))
    }

    /// Feeds one record from the peer. `trust` holds the devices this one
    /// already trusts, and refuses to pair while pairing is paused.
    pub fn receive(&mut self, record: &[u8], trust: &TrustStore) -> io::Result<Status> {
        match std::mem::replace(&mut self.stage, Stage::Done) {
            Stage::Noise(mut hs) => {
                let mut payload = vec![0u8; MAX_RECORD];
                let n = hs.read_message(record, &mut payload).map_err(crypto)?;
                payload.truncate(n);
                let answer = match (self.side, hs.is_handshake_finished()) {
                    // Message 3 carries nothing.
                    (_, true) if payload.is_empty() => None,
                    (_, true) => return Err(crypto("the last handshake message has a payload")),
                    // Message 1: the sender's encapsulation key.
                    (Side::Receiver, false) => {
                        let (ciphertext, mut secret) = kem::encapsulate(&payload)?;
                        let set = hs.set_psk(kem::PSK_LOCATION, &secret).map_err(crypto);
                        secret.zeroize();
                        set?;
                        Some(ciphertext)
                    }
                    // Message 2: the receiver's ciphertext.
                    (Side::Sender, false) => {
                        let pair = self.kem.take().ok_or_else(|| crypto("no ML-KEM key"))?;
                        let mut secret = pair.decapsulate(&payload)?;
                        let set = hs.set_psk(kem::PSK_LOCATION, &secret).map_err(crypto);
                        secret.zeroize();
                        set?;
                        Some(Vec::new())
                    }
                };
                self.stage = Stage::Noise(hs);
                if let Some(answer) = answer {
                    self.write_noise(&answer)?;
                }
                if self.noise_finished() {
                    self.enter_transport(trust)?;
                }
                Ok(Status::Waiting)
            }
            Stage::Trust => {
                let hello = self.open(record)?;
                let (&peer_trusts, name) = hello
                    .split_first()
                    .ok_or_else(|| crypto("empty trust message"))?;
                self.peer_name = clean_name(&String::from_utf8_lossy(name));
                self.paired_now = !(self.trusted && peer_trusts == 1);
                if !self.paired_now {
                    self.stage = Stage::Done;
                    return Ok(Status::Established);
                }
                if let Some(left) = trust.pairing_paused() {
                    return Err(denied(&format!(
                        "pairing is paused for {} s after failed attempts",
                        left.as_secs() + 1
                    )));
                }
                match self.side {
                    Side::Receiver => {
                        let code = match self.preset.clone() {
                            Some(code) => code,
                            None => random_code()?,
                        };
                        self.start_spake(&code)?;
                        Ok(Status::ShowCode(code))
                    }
                    Side::Sender => {
                        self.stage = Stage::Code;
                        Ok(Status::NeedsCode)
                    }
                }
            }
            Stage::Code => {
                // The receiver's SPAKE2 message, before the user typed the
                // code, which was already asked for. Only one may arrive.
                if self.early_spake.is_some() {
                    return Err(crypto("duplicate pairing message"));
                }
                self.early_spake = Some(self.open(record)?);
                self.stage = Stage::Code;
                Ok(Status::Waiting)
            }
            Stage::Spake(spake) => {
                let inbound = self.open(record)?;
                self.finish_spake(spake, &inbound)?;
                Ok(Status::Waiting)
            }
            Stage::Proof(mut key) => {
                let proof = self.open(record)?;
                let verified = self
                    .mac(&key, self.side != Side::Sender)
                    .verify_slice(&proof);
                key.zeroize();
                verified.map_err(|_| denied("the pairing code did not match"))?;
                self.stage = Stage::Done;
                Ok(Status::Established)
            }
            Stage::Done => Err(crypto("record after the handshake ended")),
        }
    }

    /// Sender: the code the user typed. Only digits count.
    pub fn enter_code(&mut self, code: &str) -> io::Result<Status> {
        if !matches!(self.stage, Stage::Code) {
            return Err(crypto("no pairing code was asked for"));
        }
        self.start_spake(code)?;
        if let Some(inbound) = self.early_spake.take() {
            let Stage::Spake(spake) = std::mem::replace(&mut self.stage, Stage::Done) else {
                return Err(crypto("unexpected handshake stage"));
            };
            self.finish_spake(spake, &inbound)?;
        }
        Ok(Status::Waiting)
    }

    /// The established link, once [`Status::Established`] was returned. If
    /// the devices paired, the caller should add the peer to its trust store
    /// (`peer_key`).
    pub fn finish(self) -> io::Result<(Session, Peer, [u8; 32])> {
        if !matches!(self.stage, Stage::Done) {
            return Err(crypto("the handshake has not ended"));
        }
        let transport = self
            .transport
            .ok_or_else(|| crypto("the handshake has not ended"))?;
        let peer = Peer {
            name: self.peer_name,
            fingerprint: fingerprint(&self.remote),
            paired_now: self.paired_now,
        };
        let session = Session {
            sealer: Sealer {
                transport: Arc::clone(&transport),
                nonce: self.send_nonce,
            },
            opener: Opener {
                transport,
                nonce: self.recv_nonce,
                buf: Vec::new(),
            },
        };
        Ok((session, peer, self.remote))
    }

    fn noise_finished(&self) -> bool {
        matches!(&self.stage, Stage::Noise(hs) if hs.is_handshake_finished())
    }

    /// Writes the next Noise message, with `payload`.
    fn write_noise(&mut self, payload: &[u8]) -> io::Result<()> {
        let Stage::Noise(hs) = &mut self.stage else {
            return Err(crypto("not in the Noise handshake"));
        };
        let mut buf = vec![0u8; MAX_RECORD];
        let n = hs.write_message(payload, &mut buf).map_err(crypto)?;
        buf.truncate(n);
        self.output.push(buf);
        Ok(())
    }

    /// Switches to encrypted records and sends the trust message.
    fn enter_transport(&mut self, trust: &TrustStore) -> io::Result<()> {
        let Stage::Noise(hs) = std::mem::replace(&mut self.stage, Stage::Trust) else {
            return Err(crypto("not in the Noise handshake"));
        };
        self.hash = hs.get_handshake_hash().to_vec();
        self.remote = hs
            .get_remote_static()
            .and_then(|k| k.try_into().ok())
            .ok_or_else(|| crypto("the peer sent no identity"))?;
        self.transport = Some(Arc::new(
            hs.into_stateless_transport_mode().map_err(crypto)?,
        ));
        self.trusted = trust.contains(&self.remote, self.peer_side());
        let mut hello = vec![u8::from(self.trusted)];
        hello.extend(self.name.bytes().take(64));
        self.seal(&hello)
    }

    fn start_spake(&mut self, code: &str) -> io::Result<()> {
        let code: String = code.chars().filter(char::is_ascii_digit).collect();
        let password = Password::new(code.as_bytes());
        let id_a = SpakeIdentity::new(b"vitral sender");
        let id_b = SpakeIdentity::new(b"vitral receiver");
        let (spake, outbound) = match self.side {
            Side::Sender => Spake2::<Ed25519Group>::start_a(&password, &id_a, &id_b),
            Side::Receiver => Spake2::<Ed25519Group>::start_b(&password, &id_a, &id_b),
        };
        self.seal(&outbound)?;
        self.stage = Stage::Spake(spake);
        Ok(())
    }

    fn finish_spake(&mut self, spake: Spake2<Ed25519Group>, inbound: &[u8]) -> io::Result<()> {
        let key = spake
            .finish(inbound)
            .map_err(|_| denied("invalid pairing message"))?;
        let proof = self.mac(&key, self.side == Side::Sender).finalize();
        self.seal(&proof.into_bytes())?;
        self.code_tested = true;
        self.stage = Stage::Proof(key);
        Ok(())
    }

    /// HMAC over the handshake hash, labelled with the sender's or the
    /// receiver's role, which binds the pairing code to this connection.
    fn mac(&self, key: &[u8], sender: bool) -> Hmac<Sha256> {
        let label: &[u8] = if sender {
            b"vitral pairing sender"
        } else {
            b"vitral pairing receiver"
        };
        let mut m = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts any key size");
        m.update(label);
        m.update(&self.hash);
        m
    }

    fn seal(&mut self, data: &[u8]) -> io::Result<()> {
        let transport = self
            .transport
            .as_ref()
            .ok_or_else(|| crypto("no keys yet"))?;
        let mut out = vec![0u8; data.len() + TAG];
        let n = transport
            .write_message(self.send_nonce, data, &mut out)
            .map_err(crypto)?;
        self.send_nonce += 1;
        out.truncate(n);
        self.output.push(out);
        Ok(())
    }

    fn open(&mut self, record: &[u8]) -> io::Result<Vec<u8>> {
        let transport = self
            .transport
            .as_ref()
            .ok_or_else(|| crypto("no keys yet"))?;
        let mut out = vec![0u8; record.len()];
        let n = transport
            .read_message(self.recv_nonce, record, &mut out)
            .map_err(crypto)?;
        self.recv_nonce += 1;
        out.truncate(n);
        Ok(out)
    }
}

#[cfg(test)]
mod tests;
