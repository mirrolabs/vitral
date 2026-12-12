// SPDX-License-Identifier: AGPL-3.0-only
//! Long-term device identities and the list of trusted peers.
//!
//! Each device has one X25519 key pair, created on first use. After pairing,
//! each side stores the other's public key with the side it paired as
//! ([`Side`]); later connections from that key as that side need no code. Files are readable
//! by their owner only.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use zeroize::Zeroize;

use crate::secure::{Side, PARAMS};

/// Failed pairings in a row that cost nothing; each further one pauses
/// pairing, for [`FIRST_PAUSE`] and then twice as long each time, up to
/// [`LONGEST_PAUSE`].
const FREE_FAILURES: u32 = 3;
const FIRST_PAUSE: Duration = Duration::from_secs(30);
const LONGEST_PAUSE: Duration = Duration::from_secs(600);

const IDENTITY_FILE: &str = "identity";
const TRUSTED_FILE: &str = "trusted";

/// The key pair that identifies this device.
#[derive(Clone)]
pub struct Identity {
    pub(crate) private: Vec<u8>,
    public: [u8; 32],
}

impl Drop for Identity {
    fn drop(&mut self) {
        self.private.zeroize();
    }
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the private key.
        f.debug_struct("Identity")
            .field("fingerprint", &self.fingerprint())
            .finish()
    }
}

impl Identity {
    /// Creates a new random identity.
    pub fn generate() -> io::Result<Self> {
        let params = PARAMS.parse().map_err(io::Error::other)?;
        let keys = snow::Builder::new(params)
            .generate_keypair()
            .map_err(io::Error::other)?;
        let public = keys
            .public
            .as_slice()
            .try_into()
            .map_err(|_| io::Error::other("unexpected public key size"))?;
        Ok(Self {
            private: keys.private,
            public,
        })
    }

    /// Loads the identity stored in `dir`, creating one if there is none.
    pub fn load_or_create(dir: &Path) -> io::Result<Self> {
        let path = dir.join(IDENTITY_FILE);
        match read_private(&path) {
            Ok(text) => Self::parse(&text).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{} is damaged", path.display()),
                )
            }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let identity = Self::generate()?;
                write_private(&path, &identity.to_text())?;
                Ok(identity)
            }
            Err(e) => Err(e),
        }
    }

    /// The identity as text, private key included, for storage where files
    /// are not available, such as a web browser's storage.
    pub fn to_text(&self) -> String {
        format!(
            "private {}\npublic {}\n",
            hex(&self.private),
            hex(&self.public)
        )
    }

    /// Reads an identity written by [`Identity::to_text`].
    pub fn from_text(text: &str) -> Option<Self> {
        Self::parse(text)
    }

    fn parse(text: &str) -> Option<Self> {
        let mut private = None;
        let mut public = None;
        for line in text.lines() {
            match line.split_once(' ') {
                Some(("private", v)) => private = unhex(v),
                Some(("public", v)) => public = unhex(v)?.try_into().ok(),
                _ => {}
            }
        }
        Some(Self {
            private: private.filter(|k: &Vec<u8>| k.len() == 32)?,
            public: public?,
        })
    }

    /// The public key, shared with peers during the handshake.
    pub fn public_key(&self) -> [u8; 32] {
        self.public
    }

    /// A short, human-readable form of the public key.
    pub fn fingerprint(&self) -> String {
        fingerprint(&self.public)
    }
}

/// One peer this device trusts.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TrustedPeer {
    /// The side the peer paired as.
    side: Side,
    /// Its long-term public key.
    key: [u8; 32],
    /// The name it announced, cleaned ([`clean_name`]).
    name: String,
}

/// Peers whose public keys this device trusts, each as the side it paired
/// as: a device paired as a sender is not thereby trusted as a receiver,
/// which would see the screen and control it.
///
/// The store also counts failed pairings, to pause pairing after repeated
/// ones (spec section 3.1); the count lasts as long as the store.
#[derive(Debug, Default)]
pub struct TrustStore {
    path: Option<PathBuf>,
    peers: Vec<TrustedPeer>,
    failures: u32,
    paused_until: Option<Instant>,
}

impl TrustStore {
    /// A store kept in memory only, for tests.
    pub fn in_memory() -> Self {
        Self::default()
    }

    /// A store kept in memory, starting from text written by
    /// [`TrustStore::to_text`]; for storage where files are not available.
    pub fn from_text(text: &str) -> Self {
        Self {
            peers: parse_peers(text),
            ..Self::default()
        }
    }

    /// The paired peers as text, one per line: side, key and name.
    pub fn to_text(&self) -> String {
        self.peers
            .iter()
            .map(|p| format!("{} {} {}\n", side_name(p.side), hex(&p.key), p.name))
            .collect()
    }

    /// Opens the store kept in `dir`.
    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join(TRUSTED_FILE);
        let peers = match read_private(&path) {
            Ok(text) => parse_peers(&text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        Ok(Self {
            path: Some(path),
            peers,
            ..Self::default()
        })
    }

    /// True if `key` belongs to a peer paired as `side`.
    pub fn contains(&self, key: &[u8; 32], side: Side) -> bool {
        self.peers.iter().any(|p| p.side == side && &p.key == key)
    }

    /// Paired peers, as (public key, name).
    pub fn peers(&self) -> impl Iterator<Item = (&[u8; 32], &str)> {
        self.peers.iter().map(|p| (&p.key, p.name.as_str()))
    }

    /// Trusts `key` as `side` from now on, and saves the store.
    pub fn add(&mut self, key: [u8; 32], side: Side, name: &str) -> io::Result<()> {
        if !self.contains(&key, side) {
            self.peers.push(TrustedPeer {
                side,
                key,
                name: clean_name(name),
            });
            self.save()?;
        }
        Ok(())
    }

    /// Forgets the peer whose key has `fingerprint` ([`fingerprint`]), in
    /// every side, and saves the store; true if there was one. It must pair
    /// again, with a new code, to connect.
    pub fn forget(&mut self, fingerprint: &str) -> io::Result<bool> {
        let before = self.peers.len();
        self.peers
            .retain(|p| self::fingerprint(&p.key) != fingerprint);
        if self.peers.len() == before {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    /// Forgets every paired peer, and saves the store.
    pub fn clear(&mut self) -> io::Result<()> {
        self.peers.clear();
        self.save()
    }

    /// How much longer pairing is refused after repeated failures, if it is.
    /// Peers that are already trusted connect all the same.
    pub fn pairing_paused(&self) -> Option<Duration> {
        let left = self.paused_until?.saturating_duration_since(Instant::now());
        (!left.is_zero()).then_some(left)
    }

    /// Records a pairing in which the peer could test a code and failed.
    pub fn pairing_failed(&mut self) {
        self.failures = self.failures.saturating_add(1);
        if let Some(extra) = self.failures.checked_sub(FREE_FAILURES) {
            let pause = FIRST_PAUSE
                .saturating_mul(1u32.checked_shl(extra).unwrap_or(u32::MAX))
                .min(LONGEST_PAUSE);
            self.paused_until = Some(Instant::now() + pause);
        }
    }

    /// Records a successful pairing, which ends the count of failures.
    pub fn pairing_succeeded(&mut self) {
        self.failures = 0;
        self.paused_until = None;
    }

    fn save(&self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        write_private(path, &self.to_text())
    }
}

fn side_name(side: Side) -> &'static str {
    match side {
        Side::Sender => "sender",
        Side::Receiver => "receiver",
    }
}

/// A peer's name as stored and shown: no control characters, 64 characters
/// at most, and no colon, which parts the log lines that name devices
/// ([`crate::log_lines`]); a colon is shown as the ratio sign, alike.
pub(crate) fn clean_name(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .map(|c| if c == ':' { '\u{2236}' } else { c })
        .take(64)
        .collect()
}

/// Reads the peers of a store. Lines without a side, written before sides
/// were stored, are skipped: those devices pair once more.
fn parse_peers(text: &str) -> Vec<TrustedPeer> {
    text.lines()
        .filter_map(|line| {
            let (side, rest) = line.split_once(' ')?;
            let side = match side {
                "sender" => Side::Sender,
                "receiver" => Side::Receiver,
                _ => return None,
            };
            let (key, name) = rest.split_once(' ').unwrap_or((rest, ""));
            Some(TrustedPeer {
                side,
                key: unhex(key)?.try_into().ok()?,
                name: clean_name(name),
            })
        })
        .collect()
}

/// The directory that holds the identity and trusted peers by default.
pub fn default_dir() -> Option<PathBuf> {
    let env = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    if cfg!(windows) {
        return env("APPDATA").map(|d| PathBuf::from(d).join("Vitral"));
    }
    if cfg!(target_os = "macos") {
        return env("HOME").map(|h| PathBuf::from(h).join("Library/Application Support/Vitral"));
    }
    env("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|d| d.join("vitral"))
}

/// A short, human-readable form of a public key: 8 bytes in groups of four
/// hex digits.
pub fn fingerprint(key: &[u8; 32]) -> String {
    key[..8].chunks(2).map(hex).collect::<Vec<_>>().join("-")
}

/// Reads a private file, and takes it away from other users if a lax mode
/// let them read it.
pub(crate) fn read_private(path: &Path) -> io::Result<String> {
    let text = fs::read_to_string(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(path)?.permissions().mode();
        if mode & 0o077 != 0 {
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        }
    }
    Ok(text)
}

/// Writes a private file whole or not at all: to a temporary file first,
/// readable by its owner only, then renamed over the old one.
pub(crate) fn write_private(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(dir)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    let temporary = path.with_file_name(name);
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = (|| {
        let mut file = options.open(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temporary, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn unhex(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    if text.len() % 2 != 0 {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identities_and_trust_survive_a_restart() {
        let dir = std::env::temp_dir().join(format!("vitral-identity-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let first = Identity::load_or_create(&dir).unwrap();
        let again = Identity::load_or_create(&dir).unwrap();
        assert_eq!(first.public_key(), again.public_key());
        assert_eq!(first.private, again.private);

        let peer = Identity::generate().unwrap();
        let mut store = TrustStore::open(&dir).unwrap();
        assert!(!store.contains(&peer.public_key(), Side::Receiver));
        store
            .add(peer.public_key(), Side::Receiver, "tablet\nwith a newline")
            .unwrap();
        let store = TrustStore::open(&dir).unwrap();
        assert!(store.contains(&peer.public_key(), Side::Receiver));
        assert_eq!(store.peers().next().unwrap().1, "tabletwith a newline");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.join(IDENTITY_FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
            let mode = fs::metadata(&dir).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
            // A file left readable by others is taken back when read.
            let path = dir.join(TRUSTED_FILE);
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
            TrustStore::open(&dir).unwrap();
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let left: Vec<_> = fs::read_dir(&dir).unwrap().flatten().collect();
        assert_eq!(left.len(), 2, "no temporary file stays behind");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_forgotten_peer_is_trusted_in_no_role_and_others_stay() {
        let (a, b) = (
            Identity::generate().unwrap().public_key(),
            Identity::generate().unwrap().public_key(),
        );
        let mut store = TrustStore::in_memory();
        store.add(a, Side::Receiver, "tablet").unwrap();
        store.add(a, Side::Sender, "tablet").unwrap();
        store.add(b, Side::Receiver, "phone").unwrap();
        assert!(store.forget(&fingerprint(&a)).unwrap());
        assert!(!store.contains(&a, Side::Receiver) && !store.contains(&a, Side::Sender));
        assert!(store.contains(&b, Side::Receiver));
        assert!(
            !store.forget(&fingerprint(&a)).unwrap(),
            "already forgotten"
        );
    }

    #[test]
    fn trust_is_bound_to_the_role_a_peer_paired_in() {
        let key = Identity::generate().unwrap().public_key();
        let mut store = TrustStore::in_memory();
        store.add(key, Side::Sender, "pc").unwrap();
        assert!(store.contains(&key, Side::Sender));
        assert!(!store.contains(&key, Side::Receiver));
        let again = TrustStore::from_text(&store.to_text());
        assert!(again.contains(&key, Side::Sender) && !again.contains(&key, Side::Receiver));
        // Lines written before roles were stored are not trusted in any role.
        let old = TrustStore::from_text(&format!("{} pc\n", hex(&key)));
        assert!(!old.contains(&key, Side::Sender) && !old.contains(&key, Side::Receiver));
    }

    #[test]
    fn pairing_pauses_after_repeated_failures_until_one_succeeds() {
        let mut store = TrustStore::in_memory();
        for _ in 0..FREE_FAILURES - 1 {
            store.pairing_failed();
            assert_eq!(store.pairing_paused(), None);
        }
        store.pairing_failed();
        let first = store.pairing_paused().unwrap();
        assert!(first <= FIRST_PAUSE && first > FIRST_PAUSE / 2);
        store.pairing_failed();
        assert!(store.pairing_paused().unwrap() > FIRST_PAUSE);
        for _ in 0..40 {
            store.pairing_failed();
        }
        assert!(store.pairing_paused().unwrap() <= LONGEST_PAUSE);
        store.pairing_succeeded();
        assert_eq!(store.pairing_paused(), None);
    }

    #[test]
    fn hex_round_trips_and_rejects_garbage() {
        assert_eq!(
            unhex(&hex(&[0, 1, 0xab, 0xff])),
            Some(vec![0, 1, 0xab, 0xff])
        );
        assert_eq!(unhex("abc"), None);
        assert_eq!(unhex("zz"), None);
        assert_eq!(fingerprint(&[0xab; 32]), "abab-abab-abab-abab");
    }
}
