// SPDX-License-Identifier: AGPL-3.0-only
//! Encrypted and authenticated links (spec section 3.1).
//!
//! 1. Both peers send an 8-byte preamble, `VTRLSEC2`.
//! 2. They run a Noise `XXpsk3` handshake (X25519, ChaCha20-Poly1305,
//!    BLAKE2s); the sender is the initiator. Each learns the other's static
//!    public key. The first two messages carry an ML-KEM-768 encapsulation
//!    key and its ciphertext, whose secret is the pre-shared key mixed in by
//!    the third ([`crate::kem`]): the link's keys are post-quantum, so a
//!    recording of it cannot be opened later with a quantum computer.
//! 3. Each says whether it already trusts that key. If either does not, the
//!    peers pair: the receiver shows a six-digit code, the user types it on
//!    the sender, and both run SPAKE2 with it. Each then proves it holds the
//!    resulting key with an HMAC over the Noise handshake hash, which binds
//!    the code to this very connection. On success each side stores the
//!    other's key, so later connections need no code.
//! 4. Vitral frames then travel inside encrypted records.
//!
//! An attacker who does not know the code gets one guess per pairing attempt;
//! recording the exchange does not help to find it offline.

use std::io::{self, BufReader, BufWriter, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use vitral_proto::Message;

use crate::handshake::{crypto, Handshake, Opener, Sealer, Status};
use crate::identity::{Identity, TrustStore};
use crate::{MessageReader, MessageWriter};

mod terminal;

pub use terminal::{host_name, read_code, TerminalPairing};

/// Standard input's commands and end, under their earlier path
/// ([`crate::stdin`]).
pub use crate::stdin::{exit_when_input_ends, COMMAND};

/// Noise protocol name.
pub const PARAMS: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";
/// First bytes on a secure link, in both directions. Any other preamble,
/// that of earlier versions (`VTRLSEC1`) included, is refused: nothing
/// falls back to their handshake, which was not post-quantum.
pub const PREAMBLE: [u8; 8] = *b"VTRLSEC2";
/// How long the peer's user may take to type the pairing code.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(120);
/// How long the steps of the handshake that need no user may take, all
/// together: a peer that connects and says nothing holds a listener no
/// longer than this.
const STEP_TIMEOUT: Duration = Duration::from_secs(15);
/// How long a write may wait for a peer that stopped reading, before the
/// link counts as lost.
pub(crate) const WRITE_TIMEOUT: Duration = Duration::from_secs(30);

/// Which end of the link this is. The sender starts the handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Sender,
    Receiver,
}

/// This end of a link being established.
#[derive(Debug, Clone, Copy)]
pub struct LocalEnd<'a> {
    /// Which end of the link this is.
    pub side: Side,
    /// This device's long-term keys.
    pub identity: &'a Identity,
    /// The name announced to the peer, stored in its list of trusted
    /// devices.
    pub name: &'a str,
}

/// How the application takes part in pairing.
pub trait Pairing {
    /// Receiver: a new code to show. Random six digits unless overridden.
    fn new_code(&mut self) -> io::Result<String> {
        random_code()
    }
    /// Receiver: shows `code` to the user.
    fn show_code(&mut self, code: &str);
    /// Sender: asks the user for the code the receiver shows.
    fn ask_code(&mut self) -> io::Result<String>;
}

/// The other end of a secure link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peer {
    /// Name the peer announced, such as its host name.
    pub name: String,
    /// Short form of its public key.
    pub fingerprint: String,
    /// True if this connection paired the two devices.
    pub paired_now: bool,
}

/// An established secure link.
pub struct SecureLink {
    pub writer: SecureWriter,
    pub reader: SecureReader,
    pub peer: Peer,
    /// On a WebTransport link, the fingerprints of the certificates the
    /// sender presents now and in the weeks ahead, the current one first,
    /// for it to tell the receiver ([`vitral_proto::Message::Certificates`]).
    pub certificates: Vec<[u8; 32]>,
    /// This computer's address the link runs on, where known: whether it
    /// came over a USB cable ([`crate::usb`]).
    pub local: Option<std::net::IpAddr>,
    /// On a WebTransport link, the audio lane the sender may open
    /// ([`crate::audio_lane`]).
    pub audio_lane: Option<Box<dyn crate::audio_lane::AudioLaneLink>>,
    /// On a WebTransport link, the unreliable datagram lane for cursor moves
    /// ([`crate::cursor_lane`]).
    pub cursor_lane: Option<Box<dyn crate::cursor_lane::CursorDatagramLink>>,
}

/// Six random decimal digits, without modulo bias.
pub fn random_code() -> io::Result<String> {
    loop {
        let mut bytes = [0u8; 4];
        crate::random::fill(&mut bytes)?;
        let n = u32::from_le_bytes(bytes);
        // Largest multiple of 1 000 000 below 2^32.
        if n < 4_294_000_000 {
            return Ok(format!("{:06}", n % 1_000_000));
        }
    }
}

/// Reads whole records from a transport.
pub trait RecordRead: Send {
    /// The next record; `Ok(None)` means the peer closed the link cleanly.
    fn read_record(&mut self) -> io::Result<Option<Vec<u8>>>;
    /// Makes reads fail once `deadline` has passed; `None` lifts it.
    /// Transports that cannot wait, such as tests in memory, ignore it.
    fn set_deadline(&mut self, _deadline: Option<Instant>) {}
}

/// A TCP stream whose reads fail once a deadline has passed, however slowly
/// the peer sends: the time allowed is for everything read until then, not
/// for each read.
pub(crate) struct Timed {
    stream: TcpStream,
    deadline: Option<Instant>,
    /// True while the socket has a read timeout set.
    limited: bool,
}

impl Timed {
    pub(crate) fn new(stream: TcpStream, deadline: Option<Instant>) -> Self {
        Self {
            stream,
            deadline,
            limited: false,
        }
    }

    pub(crate) fn set_deadline(&mut self, deadline: Option<Instant>) {
        self.deadline = deadline;
    }
}

impl Read for Timed {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let timed_out = || io::Error::new(io::ErrorKind::TimedOut, "the peer took too long");
        match self.deadline {
            Some(deadline) => {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(timed_out());
                }
                self.stream.set_read_timeout(Some(left))?;
                self.limited = true;
            }
            None if self.limited => {
                self.stream.set_read_timeout(None)?;
                self.limited = false;
            }
            None => {}
        }
        self.stream.read(buf).map_err(|e| match e.kind() {
            // What a read timeout is called differs between systems.
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => timed_out(),
            _ => e,
        })
    }
}

/// Writes whole records to a transport.
pub trait RecordWrite: Send {
    fn write_record(&mut self, record: &[u8]) -> io::Result<()>;
    fn flush(&mut self) -> io::Result<()>;
    /// Tells the peer no more records follow.
    fn close(&mut self) -> io::Result<()>;
    /// The bytes written and not yet taken by the network, where known.
    fn waiting(&self) -> usize {
        0
    }
    /// What the network says of the link, where it says anything.
    fn describe(&self) -> Option<String> {
        None
    }
}

/// Records on a byte stream: each is preceded by its length (`u16`).
struct StreamRecords<T>(T);

impl RecordRead for StreamRecords<BufReader<Timed>> {
    fn set_deadline(&mut self, deadline: Option<Instant>) {
        self.0.get_mut().set_deadline(deadline);
    }

    fn read_record(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut len = [0u8; 2];
        match self.0.read(&mut len[..1])? {
            0 => return Ok(None),
            _ => self.0.read_exact(&mut len[1..])?,
        }
        let mut data = vec![0u8; usize::from(u16::from_le_bytes(len))];
        self.0.read_exact(&mut data)?;
        Ok(Some(data))
    }
}

impl RecordWrite for StreamRecords<BufWriter<TcpStream>> {
    fn write_record(&mut self, record: &[u8]) -> io::Result<()> {
        let len = u16::try_from(record.len()).map_err(|_| crypto("record too large"))?;
        self.0.write_all(&len.to_le_bytes())?;
        self.0.write_all(record)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }

    fn close(&mut self) -> io::Result<()> {
        self.0.flush()?;
        self.0.get_ref().shutdown(Shutdown::Write)
    }
}

/// Runs the handshake and, if needed, pairing on a connected stream.
///
/// `name` is announced to the peer and stored in its list of trusted devices.
pub fn establish(
    stream: TcpStream,
    side: Side,
    identity: &Identity,
    trust: &mut TrustStore,
    pairing: &mut dyn Pairing,
    name: &str,
) -> io::Result<SecureLink> {
    stream.set_nodelay(true)?;
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
    let timed = Timed::new(stream.try_clone()?, Some(Instant::now() + STEP_TIMEOUT));
    let mut reader = BufReader::with_capacity(1 << 20, timed);
    let mut writer = BufWriter::with_capacity(1 << 20, stream.try_clone()?);

    writer.write_all(&PREAMBLE)?;
    writer.flush()?;
    let mut preamble = [0u8; 8];
    reader.read_exact(&mut preamble)?;
    if preamble != PREAMBLE {
        return Err(crypto("the peer does not speak the secure Vitral link"));
    }
    let local = stream.local_addr().ok().map(|a| a.ip());
    let local_end = LocalEnd {
        side,
        identity,
        name,
    };
    let mut link = establish_records(
        Box::new(StreamRecords(reader)),
        writes_for(side, Box::new(StreamRecords(writer)))?,
        &local_end,
        trust,
        pairing,
    )?;
    link.local = local;
    Ok(link)
}

/// The writing half of a socket link for `side`: a sender's writes never
/// wait for its peer ([`crate::queued`]); a receiver's go straight out.
pub(crate) fn writes_for(
    side: Side,
    socket: Box<dyn RecordWrite>,
) -> io::Result<Box<dyn RecordWrite>> {
    Ok(match side {
        Side::Sender => Box::new(crate::queued::Queued::start(socket)?),
        Side::Receiver => socket,
    })
}

/// Runs the handshake and, if needed, pairing over any transport of records,
/// once both peers have exchanged the preamble.
pub fn establish_records(
    reader: Box<dyn RecordRead>,
    writer: Box<dyn RecordWrite>,
    local: &LocalEnd<'_>,
    trust: &mut TrustStore,
    pairing: &mut dyn Pairing,
) -> io::Result<SecureLink> {
    let shared = Mutex::new(std::mem::replace(trust, TrustStore::in_memory()));
    let link = establish_shared(reader, writer, local, &shared, pairing);
    *trust = shared.into_inner().unwrap_or_else(|e| e.into_inner());
    link
}

/// [`establish_records`] with a trust store that other links being
/// established at the same time share: it is held only for each step, never
/// while the user types a code, so that one pairing does not hold up devices
/// already trusted, and every pairing attempt counts against the same limit.
pub fn establish_shared(
    mut reader: Box<dyn RecordRead>,
    mut writer: Box<dyn RecordWrite>,
    local: &LocalEnd<'_>,
    trust: &Mutex<TrustStore>,
    pairing: &mut dyn Pairing,
) -> io::Result<SecureLink> {
    let side = local.side;
    let locked = || -> io::Result<MutexGuard<'_, TrustStore>> {
        trust
            .lock()
            .map_err(|_| io::Error::other("the trust store is unusable"))
    };
    let code = match side {
        Side::Receiver => Some(pairing.new_code()?),
        Side::Sender => None,
    };
    let peer_side = match side {
        Side::Sender => Side::Receiver,
        Side::Receiver => Side::Sender,
    };
    let mut handshake = Handshake::new(side, local.identity, local.name, code)?;
    reader.set_deadline(Some(Instant::now() + STEP_TIMEOUT));
    let exchange = (|| {
        loop {
            for record in handshake.take_output() {
                writer.write_record(&record)?;
            }
            writer.flush()?;
            let record = reader
                .read_record()?
                .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "peer left"))?;
            let status = handshake.receive(&record, &*locked()?)?;
            match status {
                Status::Waiting => {}
                Status::ShowCode(code) => {
                    pairing.show_code(&code);
                    // The user now reads the code and types it on the peer.
                    reader.set_deadline(Some(Instant::now() + HANDSHAKE_TIMEOUT));
                }
                Status::NeedsCode => {
                    let code = pairing.ask_code()?;
                    handshake.enter_code(&code)?;
                    reader.set_deadline(Some(Instant::now() + STEP_TIMEOUT));
                }
                Status::Established => break,
            }
        }
        for record in handshake.take_output() {
            writer.write_record(&record)?;
        }
        writer.flush()
    })();
    if let Err(e) = exchange {
        // However the link failed, a peer that saw this side's proof has
        // tested one code.
        // A code nobody typed in time counts too: unknown devices must not
        // keep the question open, and trusted ones waiting behind it.
        let waited_for_code = handshake.asked_code() || handshake.showing_code();
        if handshake.code_tested() || (e.kind() == io::ErrorKind::TimedOut && waited_for_code) {
            locked()?.pairing_failed();
        }
        return Err(e);
    }
    reader.set_deadline(None);
    let (session, peer, key) = handshake.finish()?;
    if peer.paired_now {
        let mut trust = locked()?;
        trust.pairing_succeeded();
        trust.add(key, peer_side, &peer.name)?;
    }
    Ok(SecureLink {
        writer: SecureWriter {
            records: writer,
            sealer: session.sealer,
        },
        reader: SecureReader {
            records: reader,
            opener: session.opener,
        },
        peer,
        certificates: Vec::new(),
        local: None,
        audio_lane: None,
        cursor_lane: None,
    })
}

/// Sending half of a secure link.
pub struct SecureWriter {
    records: Box<dyn RecordWrite>,
    sealer: Sealer,
}

impl SecureWriter {
    /// The bytes sent and not yet taken by the network, where known: what
    /// waits on this side of a crowded link.
    pub fn waiting(&self) -> usize {
        self.records.waiting()
    }

    /// What the network says of the link, where it says anything.
    pub fn describe(&self) -> Option<String> {
        self.records.describe()
    }
}

impl MessageWriter for SecureWriter {
    fn send(&mut self, msg: &Message) -> io::Result<usize> {
        let mut wire = 0;
        for record in self.sealer.seal(msg)? {
            self.records.write_record(&record)?;
            wire += record.len() + 2;
        }
        Ok(wire)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.records.flush()
    }

    fn close(&mut self) -> io::Result<()> {
        self.records.close()
    }
}

/// Receiving half of a secure link.
pub struct SecureReader {
    records: Box<dyn RecordRead>,
    opener: Opener,
}

impl SecureReader {
    /// Makes reads fail once `deadline` has passed, as a peer that takes
    /// too long to say what it must; `None` lifts it. Transports that
    /// cannot wait ignore it.
    pub fn set_deadline(&mut self, deadline: Option<Instant>) {
        self.records.set_deadline(deadline);
    }
}

impl MessageReader for SecureReader {
    fn recv(&mut self) -> io::Result<Option<Message>> {
        loop {
            if let Some(msg) = self.opener.next_message()? {
                return Ok(Some(msg));
            }
            let Some(record) = self.records.read_record()? else {
                if !self.opener.is_mid_message() {
                    return Ok(None);
                }
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "link closed inside a frame",
                ));
            };
            self.opener.push(&record)?;
        }
    }
}

#[cfg(test)]
mod tests;
