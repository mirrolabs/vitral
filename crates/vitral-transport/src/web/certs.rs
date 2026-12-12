// SPDX-License-Identifier: AGPL-3.0-only
//! The sender's certificates for WebTransport (docs/browser-link.md).
//!
//! A browser accepts a certificate named by its fingerprint only if it is
//! valid for at most 14 days. The sender keeps a schedule: a certificate
//! valid for [`VALIDITY`] starts every [`STEP`], so each overlaps the next,
//! and they are made [`AHEAD`] in advance, so that a page can be told their
//! fingerprints before they are used. They are kept in the identity
//! directory, readable by their owner only, and reused after a restart.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use wtransport::tls::{Certificate as TlsCertificate, CertificateChain, PrivateKey};
use wtransport::Identity as TlsIdentity;

use crate::identity::{hex, read_private, unhex, write_private};

const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;
/// How long each certificate is valid: browsers accept at most 14 days.
pub const VALIDITY: u64 = 13 * DAY;
const _: () = assert!(VALIDITY <= 14 * DAY, "browsers refuse longer certificates");
/// A new certificate starts this often; each overlaps the next by a week.
pub const STEP: u64 = 6 * DAY;
/// How far ahead certificates are made.
pub const AHEAD: u64 = 56 * DAY;
/// The first line of a certificate file.
const HEADER: &str = "vitral-webtransport-certificate 1";

/// Seconds since 1970, from the system clock.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The start times of the certificates to make so that the schedule covers
/// `now` to `now + AHEAD`, given the start times of those that exist and
/// are still valid. The first starts an hour early, for clocks a little
/// behind.
fn missing_starts(existing: &[u64], now: u64) -> Vec<u64> {
    let mut next = match existing.iter().max() {
        Some(&last) => last + STEP,
        None => now.saturating_sub(HOUR),
    };
    let mut starts = Vec::new();
    while next <= now + AHEAD {
        starts.push(next);
        next += STEP;
    }
    starts
}

/// One certificate of the schedule, with its private key.
pub struct Certificate {
    /// Start of validity, in seconds since 1970; it ends [`VALIDITY`] later.
    pub not_before: u64,
    der: Vec<u8>,
    key: Vec<u8>,
}

impl Certificate {
    fn make(not_before: u64) -> io::Result<Self> {
        let at = |t: u64| {
            OffsetDateTime::from_unix_timestamp(t as i64)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))
        };
        let identity = TlsIdentity::self_signed_builder()
            .subject_alt_names(["vitral.local"])
            .not_before(at(not_before)?)
            .not_after(at(not_before + VALIDITY)?)
            .build()
            .map_err(io::Error::other)?;
        let der = identity.certificate_chain().as_slice()[0].der().to_vec();
        let key = identity.private_key().secret_der().to_vec();
        Ok(Self {
            not_before,
            der,
            key,
        })
    }

    fn is_valid_at(&self, t: u64) -> bool {
        self.not_before <= t && t < self.not_before + VALIDITY
    }

    /// The SHA-256 of the certificate, as browsers check it.
    pub fn fingerprint(&self) -> [u8; 32] {
        Sha256::digest(&self.der).into()
    }

    /// The certificate and key, for the WebTransport server.
    pub fn tls_identity(&self) -> io::Result<TlsIdentity> {
        let certificate = TlsCertificate::from_der(self.der.clone())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        Ok(TlsIdentity::new(
            CertificateChain::single(certificate),
            PrivateKey::from_der_pkcs8(self.key.clone()),
        ))
    }

    fn file(dir: &Path, not_before: u64) -> PathBuf {
        dir.join(format!("{not_before}.cert"))
    }

    fn save(&self, dir: &Path) -> io::Result<()> {
        let text = format!("{HEADER}\n{}\n{}\n", hex(&self.der), hex(&self.key));
        write_private(&Self::file(dir, self.not_before), &text)
    }

    fn load(path: &Path) -> Option<Self> {
        let not_before = path.file_stem()?.to_str()?.parse().ok()?;
        let text = read_private(path).ok()?;
        let mut lines = text.lines();
        if lines.next()? != HEADER {
            return None;
        }
        let der = unhex(lines.next()?)?;
        let key = unhex(lines.next()?)?;
        Some(Self {
            not_before,
            der,
            key,
        })
    }
}

/// The sender's certificates, oldest first.
pub struct Schedule {
    certificates: Vec<Certificate>,
}

impl Schedule {
    /// Loads the certificates kept in `dir`, removes those that expired and
    /// makes those missing, so that the schedule covers `now` to
    /// `now + AHEAD`.
    pub fn load_or_create(dir: &Path, now: u64) -> io::Result<Self> {
        let dir = dir.join("webtransport");
        let mut certificates = Vec::new();
        if let Ok(entries) = fs::read_dir(&dir) {
            for path in entries.flatten().map(|e| e.path()) {
                if path.extension().is_none_or(|e| e != "cert") {
                    continue;
                }
                match Certificate::load(&path) {
                    Some(c) if c.not_before + VALIDITY > now => certificates.push(c),
                    // Expired or unreadable: no page may still name it.
                    _ => fs::remove_file(&path)?,
                }
            }
        }
        let starts: Vec<u64> = certificates.iter().map(|c| c.not_before).collect();
        for start in missing_starts(&starts, now) {
            let certificate = Certificate::make(start)?;
            certificate.save(&dir)?;
            certificates.push(certificate);
        }
        certificates.sort_by_key(|c| c.not_before);
        Ok(Self { certificates })
    }

    /// The certificate to present at `now`: of those valid, the one that
    /// started last, so it stays valid longest.
    pub fn current(&self, now: u64) -> Option<&Certificate> {
        self.certificates.iter().rev().find(|c| c.is_valid_at(now))
    }

    /// The fingerprints of the current certificate and of the `count - 1`
    /// that follow it.
    pub fn fingerprints(&self, now: u64, count: usize) -> Vec<[u8; 32]> {
        let Some(current) = self.current(now) else {
            return Vec::new();
        };
        self.certificates
            .iter()
            .filter(|c| c.not_before >= current.not_before)
            .take(count)
            .map(Certificate::fingerprint)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_schedule_covers_the_weeks_ahead_with_overlapping_certificates() {
        let now = 1_800_000_000;
        let starts = missing_starts(&[], now);
        assert_eq!(starts[0], now - HOUR);
        assert!(*starts.last().unwrap() + VALIDITY > now + AHEAD);
        for pair in starts.windows(2) {
            // Each starts before the previous one ends, a week before.
            assert_eq!(pair[1] - pair[0], STEP);
            assert!(pair[0] + VALIDITY >= pair[1] + 7 * DAY);
        }
        // Later, only the missing ones are made, after the last one.
        let later = missing_starts(&starts, now + 10 * DAY);
        assert_eq!(later[0], starts.last().unwrap() + STEP);
    }

    #[test]
    fn certificates_are_kept_and_rotated() {
        let dir = std::env::temp_dir().join(format!("vitral-certs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let now = now();
        let schedule = Schedule::load_or_create(&dir, now).unwrap();
        let first = schedule.fingerprints(now, 2);
        assert_eq!(first.len(), 2);
        assert!(schedule.current(now).unwrap().tls_identity().is_ok());

        // After a restart the same certificates are used.
        let again = Schedule::load_or_create(&dir, now).unwrap();
        assert_eq!(again.fingerprints(now, 2), first);

        // A week later the next certificate is current, and the first one
        // has not expired yet.
        let week = Schedule::load_or_create(&dir, now + 7 * DAY).unwrap();
        assert_eq!(week.fingerprints(now + 7 * DAY, 1), first[1..2]);

        // Two weeks later the first one has expired and is removed.
        let gone = Schedule::load_or_create(&dir, now + 14 * DAY).unwrap();
        assert!(gone
            .certificates
            .iter()
            .all(|c| c.fingerprint() != first[0]));
        let _ = fs::remove_dir_all(&dir);
    }
}
