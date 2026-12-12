// SPDX-License-Identifier: AGPL-3.0-only
//! A quiet note that asks people who use Vitral a lot to support the
//! project ([`crate::ui::support`]), and when it may show.
//!
//! Use is counted on this computer only, in the file `support`
//! ([`crate::config`]), and sent nowhere: the sessions in which a device
//! showed the screen for five minutes in a row, and the time devices
//! showed it in all. The note may show once there were [`SESSIONS`] such
//! sessions and [`SHARED`] of sharing; only while no device shows the
//! screen; at most once every [`BETWEEN`]; not for [`LATER`] after "Not
//! now", nor for [`THANKED`] after "Support"; and never after "Don't show
//! again".

use std::time::{SystemTime, UNIX_EPOCH};

/// The donation page, the website's (`website/src/data/site.ts`).
pub const DONATE_URL: &str = "https://buymeacoffee.com/yonathandev";

/// A day, in seconds.
pub const DAY: u64 = 24 * 60 * 60;
/// The sessions, and the time shared in all, before the note may show.
pub const SESSIONS: u32 = 5;
pub const SHARED: u64 = 3 * 60 * 60;
/// How long a device shows the screen, in a row, for a session to count.
pub const LONG_ENOUGH: u64 = 5 * 60;
/// The least time between two showings of the note.
pub const BETWEEN: u64 = 30 * DAY;
/// How long the note keeps away after "Not now", and after "Support".
pub const LATER: u64 = 30 * DAY;
pub const THANKED: u64 = 180 * DAY;
/// The most time one look counts: a clock set forward, or a computer
/// that slept, adds no more.
const STEP: u64 = 60;
/// The time shared is written down at least this often while devices
/// show the screen.
const SAVE_EVERY: u64 = 5 * 60;

/// The time, in seconds since 1970.
pub trait Clock {
    fn now(&self) -> u64;
}

/// The computer's clock.
#[derive(Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }
}

/// Where the use is kept.
pub trait Store {
    fn load(&self) -> Option<String>;
    fn save(&mut self, text: &str);
}

/// The file `support` in the application's folder.
#[derive(Default)]
pub struct FileStore;

const FILE: &str = "support";

impl Store for FileStore {
    fn load(&self) -> Option<String> {
        crate::config::file(FILE).and_then(|f| crate::config::read(&f))
    }

    fn save(&mut self, text: &str) {
        if let Some(file) = crate::config::file(FILE) {
            crate::config::write(&file, text);
        }
    }
}

/// What is kept: the sessions that counted, the seconds shared, when the
/// note last showed, until when it keeps away, and whether it never shows
/// again.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Usage {
    pub sessions: u32,
    pub shared: u64,
    pub shown: Option<u64>,
    pub away_until: Option<u64>,
    pub never: bool,
}

impl Usage {
    /// As kept in the file: one `name=value` a line.
    pub fn text(&self) -> String {
        let mut lines = vec![
            format!("sessions={}", self.sessions),
            format!("shared={}", self.shared),
        ];
        lines.extend(self.shown.map(|t| format!("shown={t}")));
        lines.extend(self.away_until.map(|t| format!("away-until={t}")));
        if self.never {
            lines.push("never=yes".into());
        }
        lines.join("\n") + "\n"
    }

    /// What `text` says; what cannot be read keeps its default.
    pub fn parse(text: &str) -> Self {
        let mut usage = Self::default();
        for (name, value) in text.lines().filter_map(|l| l.split_once('=')) {
            let value = value.trim();
            match name.trim() {
                "sessions" => usage.sessions = value.parse().unwrap_or(0),
                "shared" => usage.shared = value.parse().unwrap_or(0),
                "shown" => usage.shown = value.parse().ok(),
                "away-until" => usage.away_until = value.parse().ok(),
                "never" => usage.never = value == "yes",
                _ => {}
            }
        }
        usage
    }
}

/// What the user answered the note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// "Support": the donation page opens.
    Support,
    NotNow,
    Never,
}

/// The session of sharing under way: whether it counted yet, and while
/// devices show the screen, how long they have in a row and when it was
/// last looked at.
#[derive(Default)]
struct Session {
    counted: bool,
    stretch: u64,
    last: Option<u64>,
}

/// The use counted, and the note.
pub struct Support<S: Store = FileStore, C: Clock = SystemClock> {
    store: S,
    clock: C,
    usage: Usage,
    session: Option<Session>,
    /// The note is up, since it showed in this run.
    open: bool,
    /// Seconds shared not written down yet.
    unsaved: u64,
}

impl Default for Support {
    fn default() -> Self {
        Self::new(FileStore, SystemClock)
    }
}

impl<S: Store, C: Clock> Support<S, C> {
    /// The use kept in `store`, timed by `clock`.
    pub fn new(store: S, clock: C) -> Self {
        let usage = store.load().map(|t| Usage::parse(&t)).unwrap_or_default();
        Self {
            store,
            clock,
            usage,
            session: None,
            open: false,
            unsaved: 0,
        }
    }

    /// The use counted so far.
    #[cfg(test)]
    pub fn usage(&self) -> &Usage {
        &self.usage
    }

    /// Counts the use, each time the application looks: whether it
    /// `shares` this screen, and whether a device shows it (`live`). A
    /// device that shows it takes the note away.
    pub fn track(&mut self, shares: bool, live: bool) {
        let now = self.clock.now();
        if live {
            self.open = false;
        }
        if !shares {
            if self.session.take().is_some() {
                self.flush();
            }
            return;
        }
        let session = self.session.get_or_insert_with(Session::default);
        if !live {
            session.stretch = 0;
            if session.last.take().is_some() {
                self.flush();
            }
            return;
        }
        let step = session
            .last
            .map_or(0, |last| now.saturating_sub(last).min(STEP));
        session.last = Some(now);
        session.stretch += step;
        self.usage.shared = self.usage.shared.saturating_add(step);
        self.unsaved += step;
        if !session.counted && session.stretch >= LONG_ENOUGH {
            session.counted = true;
            self.usage.sessions = self.usage.sessions.saturating_add(1);
            self.save();
        } else if self.unsaved >= SAVE_EVERY {
            self.save();
        }
    }

    /// Whether the note shows on the sharing screen, which is `quiet`
    /// while no device shows it. The first time it does, it counts as
    /// shown.
    pub fn note(&mut self, quiet: bool) -> bool {
        if !quiet {
            return false;
        }
        if self.open {
            return true;
        }
        let now = self.clock.now();
        if !self.due(now) {
            return false;
        }
        self.open = true;
        self.usage.shown = Some(now);
        self.save();
        true
    }

    /// Whether the note may show now.
    fn due(&self, now: u64) -> bool {
        let u = &self.usage;
        let since = |at: Option<u64>, wait: u64| at.is_none_or(|t| now >= t.saturating_add(wait));
        !u.never
            && u.sessions >= SESSIONS
            && u.shared >= SHARED
            && since(u.shown, BETWEEN)
            && since(u.away_until, 0)
    }

    /// Takes in the user's answer, in the note or, for "Support", in the
    /// menu.
    pub fn answer(&mut self, answer: Answer) {
        let now = self.clock.now();
        self.open = false;
        match answer {
            Answer::Support => self.usage.away_until = Some(now.saturating_add(THANKED)),
            Answer::NotNow => self.usage.away_until = Some(now.saturating_add(LATER)),
            Answer::Never => self.usage.never = true,
        }
        self.save();
    }

    /// Writes down the time shared, if any is not yet.
    fn flush(&mut self) {
        if self.unsaved > 0 {
            self.save();
        }
    }

    fn save(&mut self) {
        self.unsaved = 0;
        self.store.save(&self.usage.text());
    }
}

impl<S: Store, C: Clock> Drop for Support<S, C> {
    fn drop(&mut self) {
        self.flush();
    }
}

#[cfg(test)]
mod tests;
