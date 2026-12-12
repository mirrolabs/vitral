// SPDX-License-Identifier: AGPL-3.0-only
//! The sender running: what it said, taken in as the window shows it.

use std::collections::VecDeque;
use std::time::Instant;

use super::{Device, Page, Target, LOG_LINES};
use crate::events::{ProgramEvent, SoundAt, Stats};
use crate::monitors::Monitor;
use crate::runner::Runner;
use crate::troubles::Trouble;
use crate::ui::qr::Qr;

/// `vitral-display` running.
pub struct Sharing {
    pub(super) runner: Runner,
    /// Where it sends.
    pub target: Target,
    /// The address devices open, and its QR code.
    pub address: Option<String>,
    pub qr: Option<Qr>,
    /// The sender asks for a pairing code; what has been typed of it.
    pub asking: bool,
    pub code: String,
    pub devices: Vec<Device>,
    pub stats: Stats,
    /// The codecs videos go as; `Some(None)` without an encoder.
    pub codecs: Option<Option<String>>,
    pub video_playing: bool,
    /// The video playing goes uncoded: no card could code it.
    pub video_uncoded: bool,
    /// The last problem, and the program's own words.
    pub problem: Option<(Trouble, String)>,
    /// When the program started, and when it ended, if it did.
    pub started: Instant,
    pub ended: Option<Instant>,
    pub log: VecDeque<String>,
    /// The video encoders the program said it codes with, in order.
    pub(super) coders: Vec<String>,
    /// Devices extend the desktop, each with a monitor of its own; each may
    /// mirror one that exists instead ([`Sharing::set_shows`]).
    pub extends: bool,
    /// Where the computer's sound plays.
    pub sound_at: SoundAt,
    /// The monitors of this computer a device may mirror.
    pub monitors: Vec<Monitor>,
    /// Whether the desktop lists its windows for devices to bring, once
    /// the sender says.
    pub windows_listed: Option<bool>,
    /// A device asked for the desktop's windows, which come once the user
    /// logs in again.
    pub windows_after_login: bool,
}

impl Sharing {
    pub(super) fn apply(&mut self, event: ProgramEvent, page: Page) {
        match event {
            ProgramEvent::Page(url) if page == Page::Website => self.show_address(url),
            ProgramEvent::LocalPage(url) if page == Page::Local || self.address.is_none() => {
                if page == Page::Local {
                    self.show_address(url);
                }
            }
            ProgramEvent::AskCode => {
                self.asking = true;
                self.code.clear();
            }
            ProgramEvent::Paired(_) => self.asking = false,
            ProgramEvent::Connected(arrival) => self.connected(arrival),
            ProgramEvent::Sound(at) => self.sound_at = at,
            ProgramEvent::NoSound(id) => self.no_sound(&id),
            ProgramEvent::Asked(id, asked) => self.asked(&id, &asked),
            ProgramEvent::Left(Some(name)) => self.left(&name),
            ProgramEvent::Stats(stats) => self.stats = stats,
            ProgramEvent::Codecs(codecs) => self.codecs = Some(codecs),
            ProgramEvent::VideoPlays(playing) => {
                self.video_playing = playing;
                if !playing {
                    self.video_uncoded = false;
                }
            }
            ProgramEvent::Problem(text) => {
                let trouble = Trouble::of(&text);
                self.video_uncoded |= trouble.uncoded();
                self.extends &= trouble != Trouble::NoExtend;
                self.problem = Some((trouble, text.clone()));
                self.keep(text);
            }
            // Sharing goes on without the windows: for the log, not a
            // problem.
            ProgramEvent::Windows { listed, text } => {
                self.windows_listed = Some(listed);
                self.keep(text);
            }
            ProgramEvent::WindowsAfterLogin(text) => {
                self.windows_after_login = true;
                self.keep(text);
            }
            ProgramEvent::Ended => self.end(),
            ProgramEvent::Log(text) => {
                if let Some((_, coder)) = text.split_once(" are coded by ") {
                    let coder = coder.trim_end_matches(" instead").trim();
                    self.coders.push(coder.to_owned());
                }
                self.keep(text);
            }
            _ => {}
        }
    }

    fn show_address(&mut self, url: String) {
        self.qr = Qr::new(&url);
        self.address = Some(url);
    }

    pub(super) fn keep(&mut self, line: String) {
        if self.log.len() == LOG_LINES {
            self.log.pop_front();
        }
        self.log.push_back(line);
    }

    /// Types the pairing code into the program.
    pub fn submit_code(&mut self) {
        let digits: String = self.code.chars().filter(char::is_ascii_digit).collect();
        if self.runner.type_code(&digits).is_ok() {
            self.asking = false;
        }
        self.code.clear();
    }

    /// True if a device shows this screen now.
    pub fn live(&self) -> bool {
        self.devices.iter().any(|d| d.connected)
    }

    /// Asks the sender, while it runs, to mark in its log what the user saw
    /// wrong (its command `seen`: every device's black box says what it
    /// lacks of the screen). True if it was asked.
    pub fn mark_seen(&mut self) -> bool {
        self.ended.is_none() && self.runner.command("seen").is_ok()
    }
}
