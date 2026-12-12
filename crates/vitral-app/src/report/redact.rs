// SPDX-License-Identifier: AGPL-3.0-only
//! What a problem report leaves out: the user's home folder and name, the
//! computer's name, network addresses (loopback and unspecified ones
//! stay), keys, certificate hashes and fingerprints, and pairing codes.
//! Each address or key becomes a numbered placeholder (`<ip-1>`,
//! `<key-2>`), the same one each time it comes back, so that a log can
//! still be followed. Any text is taken; nothing here panics.

use std::net::{Ipv4Addr, Ipv6Addr};

/// The least length of a run of hexadecimal or base64 taken as a key or
/// a hash, and of a name replaced wherever it stands alone.
const LONG: usize = 32;
const NAME: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Ip,
    Key,
}

/// Leaves out of texts what could tell who or where the user is.
pub struct Redactor {
    home: Option<String>,
    user: Option<String>,
    host: Option<String>,
    /// What was replaced, in order, to number the placeholders.
    seen: Vec<(Kind, String)>,
}

impl Redactor {
    /// For the home folder `home`, the user `user` and the computer `host`.
    pub fn new(home: Option<&str>, user: Option<&str>, host: Option<&str>) -> Self {
        let keep = |s: Option<&str>, least: usize| {
            s.map(str::trim)
                .filter(|s| s.chars().count() >= least && *s != "/")
                .map(str::to_owned)
        };
        Self {
            home: keep(home, 4),
            user: keep(user, NAME),
            host: keep(host, NAME),
            seen: Vec::new(),
        }
    }

    /// For this computer's user, as the environment says.
    pub fn from_env() -> Self {
        let env = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        let (home, user, host) = if cfg!(windows) {
            (env("USERPROFILE"), env("USERNAME"), env("COMPUTERNAME"))
        } else {
            let host = env("HOSTNAME").or_else(|| {
                std::fs::read_to_string("/etc/hostname")
                    .ok()
                    .map(|h| h.trim().to_owned())
            });
            (env("HOME"), env("USER").or_else(|| env("LOGNAME")), host)
        };
        Self::new(home.as_deref(), user.as_deref(), host.as_deref())
    }

    /// `text` with all that is left out replaced.
    pub fn text(&mut self, text: &str) -> String {
        let mut text = text.to_owned();
        if let Some(home) = self.home.clone() {
            for form in [
                home.clone(),
                home.replace('\\', "/"),
                home.replace('\\', "\\\\"),
            ] {
                text = replace(&text, &form, "<home>", true);
            }
        }
        text = user_folders(&text);
        for (name, with) in [(self.user.clone(), "<user>"), (self.host.clone(), "<host>")] {
            if let Some(name) = name {
                text = replace(&text, &name, with, true);
            }
        }
        text = codes(&text);
        text = self.scan(
            &text,
            |c| c.is_ascii_hexdigit() || c == ':' || c == '.',
            Self::ipv6,
        );
        text = self.scan(&text, |c| c.is_ascii_digit() || c == '.', Self::ipv4);
        self.scan(&text, is_token, Self::token)
    }

    /// The placeholder of `value`, of `kind`: numbered in the order first
    /// seen.
    fn label(&mut self, kind: Kind, value: &str) -> String {
        let same = self.seen.iter().filter(|(k, _)| *k == kind);
        let number = match same.clone().position(|(_, v)| v == value) {
            Some(index) => index + 1,
            None => {
                let next = same.count() + 1;
                self.seen.push((kind, value.to_owned()));
                next
            }
        };
        let name = match kind {
            Kind::Ip => "ip",
            Kind::Key => "key",
        };
        format!("<{name}-{number}>")
    }

    /// `text` with each run of the characters `part` that stands alone (no
    /// letter or digit against either end) as `judge` would have it.
    fn scan(
        &mut self,
        text: &str,
        part: fn(char) -> bool,
        judge: fn(&mut Self, &str) -> Option<String>,
    ) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        let mut previous: Option<char> = None;
        while let Some(c) = rest.chars().next() {
            if part(c) && !previous.is_some_and(is_word) {
                let end = rest.find(|c| !part(c)).unwrap_or(rest.len());
                let (run, after) = rest.split_at(end);
                let alone = !after.chars().next().is_some_and(is_word);
                let judged = if alone { judge(self, run) } else { None };
                out.push_str(judged.as_deref().unwrap_or(run));
                previous = run.chars().last();
                rest = after;
            } else {
                out.push(c);
                previous = Some(c);
                rest = &rest[c.len_utf8()..];
            }
        }
        out
    }

    /// An IPv6 address, or a fingerprint in pairs of hexadecimal digits
    /// between colons (`AB:CD:…`, six pairs or more, as a MAC address).
    fn ipv6(&mut self, run: &str) -> Option<String> {
        if run.matches(':').count() < 2 {
            return None;
        }
        self.address(run, |s| s.parse::<Ipv6Addr>().ok().map(Kept::v6))
            .or_else(|| {
                let core = run.trim_end_matches([':', '.']);
                let pairs: Vec<&str> = core.split(':').collect();
                let fingerprint = pairs.len() >= 6
                    && pairs
                        .iter()
                        .all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()));
                fingerprint.then(|| self.label(Kind::Key, core) + &run[core.len()..])
            })
    }

    fn ipv4(&mut self, run: &str) -> Option<String> {
        self.address(run, |s| s.parse::<Ipv4Addr>().ok().map(Kept::v4))
    }

    /// The placeholder of the address `run` is, or is with the dots and
    /// colons that end a sentence or a label taken off; none for an
    /// address that tells nothing (loopback, unspecified).
    fn address(&mut self, run: &str, parse: fn(&str) -> Option<Kept>) -> Option<String> {
        let core = run.trim_end_matches([':', '.']);
        let (address, kept) = [run, core]
            .into_iter()
            .find_map(|s| parse(s).map(|k| (s, k)))?;
        (!kept.0).then(|| self.label(Kind::Ip, address) + &run[address.len()..])
    }

    /// A key, a hash or a fingerprint: groups of four hexadecimal digits
    /// between dashes (as Vitral prints a device's key), or a long run of
    /// hexadecimal or base64: both cases and digits, and few of the signs
    /// that part the words of a name or the folders of a path (about one in
    /// thirty in base64).
    fn token(&mut self, run: &str) -> Option<String> {
        let hex = |s: &str| s.chars().all(|c| c.is_ascii_hexdigit());
        let groups: Vec<&str> = run.split('-').collect();
        let fingerprint = groups.len() >= 2 && groups.iter().all(|g| g.len() == 4 && hex(g));
        let signs = run.chars().filter(|c| !c.is_ascii_alphanumeric()).count();
        let base64 = run.len() >= LONG
            && signs * 10 <= run.len()
            && run.chars().any(|c| c.is_ascii_uppercase())
            && run.chars().any(|c| c.is_ascii_lowercase())
            && run.chars().any(|c| c.is_ascii_digit());
        let key = fingerprint || (run.len() >= LONG && hex(run)) || base64;
        key.then(|| self.label(Kind::Key, run))
    }
}

/// Whether an address is kept: loopback and unspecified ones tell nothing.
struct Kept(bool);

impl Kept {
    fn v4(ip: Ipv4Addr) -> Self {
        Self(ip.is_loopback() || ip.is_unspecified())
    }

    fn v6(ip: Ipv6Addr) -> Self {
        Self(ip.is_loopback() || ip.is_unspecified())
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// A character of a key in hexadecimal or base64 (with its URL form; its
/// padding, `=`, is left after the placeholder, which keeps `name=value`
/// apart).
fn is_token(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '_' | '-')
}

/// `text` with each `needle`, in any case of its ASCII letters (where
/// `whole`, only where it stands alone as a word), replaced by `with`.
fn replace(text: &str, needle: &str, with: &str, whole: bool) -> String {
    let (bytes, wanted) = (text.as_bytes(), needle.as_bytes());
    if wanted.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let (mut at, mut copied) = (0, 0);
    while let Some(window) = bytes.get(at..at + wanted.len()) {
        let end = at + wanted.len();
        let found = window.eq_ignore_ascii_case(wanted)
            && text.is_char_boundary(at)
            && text.is_char_boundary(end)
            && (!whole || alone(text, at, end));
        if found {
            out.push_str(text.get(copied..at).unwrap_or_default());
            out.push_str(with);
            (at, copied) = (end, end);
        } else {
            at += 1;
        }
    }
    out.push_str(text.get(copied..).unwrap_or_default());
    out
}

/// Whether `text[start..end]` stands alone as a word, and is not the
/// inside of a placeholder.
fn alone(text: &str, start: usize, end: usize) -> bool {
    let before = text.get(..start).and_then(|s| s.chars().next_back());
    let after = text.get(end..).and_then(|s| s.chars().next());
    let placeholder = before == Some('<') && after == Some('>');
    !before.is_some_and(is_word) && !after.is_some_and(is_word) && !placeholder
}

/// The folders of users (`/home/NAME`, `C:\Users\NAME`, `/Users/NAME`, also
/// as escaped in quoted text), each name replaced by `<user>`.
fn user_folders(text: &str) -> String {
    let mut text = text.to_owned();
    for marker in ["/home/", "\\users\\", "/users/", "\\\\users\\\\"] {
        let mut out = String::with_capacity(text.len());
        let mut rest = text.as_str();
        while let Some(at) = find(rest, marker) {
            let (head, tail) = rest.split_at(at + marker.len());
            out.push_str(head);
            let end = tail
                .find(|c: char| c.is_whitespace() || "/\\\"'<>|:),;".contains(c))
                .unwrap_or(tail.len());
            if end > 0 {
                out.push_str("<user>");
            }
            rest = &tail[end..];
        }
        out.push_str(rest);
        text = out;
    }
    text
}

/// Where `needle`, in lower case, is in `text`, in any case.
fn find(text: &str, needle: &str) -> Option<usize> {
    let wanted = needle.as_bytes();
    text.as_bytes()
        .windows(wanted.len())
        .enumerate()
        .find(|(at, w)| w.eq_ignore_ascii_case(wanted) && text.is_char_boundary(*at))
        .map(|(at, _)| at)
}

/// `text` with the digits after `code:` or `code=` (in any case; four to
/// eight, spaces between allowed, as `Pairing code:  123 456`) replaced by
/// `<code>`.
fn codes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = find(rest, "code") {
        let (head, tail) = rest.split_at(at + 4);
        out.push_str(head);
        rest = tail;
        let Some(after) = tail.strip_prefix([':', '=']) else {
            continue;
        };
        let start = tail.len() - after.trim_start().len();
        let digits = &tail[start..];
        let end = digits
            .find(|c: char| !c.is_ascii_digit() && c != ' ')
            .unwrap_or(digits.len());
        let number = digits[..end].trim_end();
        let count = number.chars().filter(char::is_ascii_digit).count();
        if (4..=8).contains(&count) {
            out.push_str(&tail[..start]);
            out.push_str("<code>");
            rest = &digits[number.len()..];
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests;
