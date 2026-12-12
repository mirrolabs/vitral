// SPDX-License-Identifier: AGPL-3.0-only
//! What the programs the application runs say, as events: each line they
//! write is read for what the window shows. The lines a sender writes for
//! the window are those of [`vitral_transport::log_lines`].

use vitral_transport::log_lines::{self, ExtensionDone};

/// One thing a program said.
#[derive(Debug, Clone, PartialEq)]
pub enum ProgramEvent {
    /// The address a receiving device opens, from the website (scanned as a
    /// QR code).
    Page(String),
    /// The address of the page the sender serves itself.
    LocalPage(String),
    /// The sender asks for the pairing code a new device shows.
    AskCode,
    /// The receiver shows a pairing code, for the sender's user to type.
    ShowCode(String),
    /// A device was paired.
    Paired(String),
    /// A device connected and shows the screen.
    Connected(Arrival),
    /// A device left: its name, when the line gives it.
    Left(Option<String>),
    /// Timings of the last second.
    Stats(Stats),
    /// The codecs videos are sent as, or `None` without an encoder.
    Codecs(Option<String>),
    /// A video plays on the screen (true), or stopped.
    VideoPlays(bool),
    /// The receiver listens on this address.
    Listening(String),
    /// Where the computer's sound plays now.
    Sound(SoundAt),
    /// The sound was asked for on a device, by its fingerprint, none of
    /// whose links takes it.
    NoSound(String),
    /// A device asked for itself, by its fingerprint, what the window
    /// offers for it ([`crate::share::asked`]).
    Asked(String, crate::share::asked::Asked),
    /// Whether the desktop lists its windows for devices to bring, and the
    /// line that says so. Sharing goes on either way: a desktop that lists
    /// none is not a problem.
    Windows { listed: bool, text: String },
    /// A device's user asked for the desktop's windows, which come once the
    /// user here logs in again: the line.
    WindowsAfterLogin(String),
    /// What `vitral-display --update-gnome-extension` did with Vitral's GNOME
    /// Shell extension, and whether GNOME runs it now.
    GnomeExtension(ExtensionDone, bool),
    /// Something went wrong.
    Problem(String),
    /// Any other line, for the log.
    Log(String),
    /// The program ended.
    Ended,
}

/// A device that connected: its name, its fingerprint, which names it to
/// the sender, whether it is linked by a USB cable, and whether its link
/// takes the computer's sound (the feature `opus`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Arrival {
    pub name: String,
    pub id: Option<String>,
    pub usb: bool,
    pub sound: bool,
}

/// Where the computer's sound plays, as the sender says ("audio: plays on
/// NAME (FINGERPRINT)"): on a device, by its fingerprint, muted there or
/// not, or nowhere.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SoundAt {
    #[default]
    Nowhere,
    Plays(String),
    Muted(String),
}

/// Timings of one second.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Stats {
    pub fps: f32,
    /// How many times the screen changed in that second, where the sender
    /// says: what the frames sent are counted against.
    pub changed: Option<f32>,
    pub mbit: f32,
    pub round_trip_ms: f32,
}

/// The lines the window acts on, tried in this order. Each takes the text of
/// a line, without the program's name, and gives its event, or `None` to
/// try the next. A line that none of them takes goes to [`other`].
const RECOGNISED: [fn(&str) -> Option<ProgramEvent>; 18] = [
    |t| t.strip_prefix("audio: ").and_then(sound),
    |t| {
        t.strip_prefix(log_lines::PAGE)
            .map(|url| ProgramEvent::Page(first_word(url)))
    },
    local_page,
    |t| crate::share::asked::parse(t).map(|(id, asked)| ProgramEvent::Asked(id, asked)),
    |t| {
        t.starts_with(log_lines::ASK_CODE)
            .then_some(ProgramEvent::AskCode)
    },
    shown_code,
    |t| {
        t.strip_prefix(log_lines::PAIRED)
            .map(|rest| ProgramEvent::Paired(name_before_fingerprint(rest)))
    },
    connected,
    |t| (t.contains("frames/s") || t.contains(" fps ")).then(|| ProgramEvent::Stats(stats(t))),
    |t| {
        after(t, "videos on the screen are sent as ")
            .map(|codecs| ProgramEvent::Codecs(Some(codecs.to_owned())))
    },
    |t| {
        t.starts_with("no video encoder found")
            .then_some(ProgramEvent::Codecs(None))
    },
    |t| {
        t.starts_with("a video plays at")
            .then_some(ProgramEvent::VideoPlays(true))
    },
    |t| {
        t.starts_with("the video stopped")
            .then_some(ProgramEvent::VideoPlays(false))
    },
    |t| {
        t.strip_prefix("listening on ")
            .map(|addr| ProgramEvent::Listening(first_word(addr)))
    },
    left,
    windows,
    |t| {
        t.starts_with(log_lines::WINDOWS_AFTER_LOGIN)
            .then(|| ProgramEvent::WindowsAfterLogin(t.to_owned()))
    },
    |t| {
        t.strip_prefix(log_lines::GNOME_EXTENSION)
            .and_then(log_lines::read_gnome_extension)
            .map(|(done, running)| ProgramEvent::GnomeExtension(done, running))
    },
];

/// The event a line stands for.
pub fn parse(line: &str) -> ProgramEvent {
    let line = line.trim_end();
    // "vitral-display: message": the program's name goes.
    let text = line
        .split_once(": ")
        .filter(|(program, _)| program.starts_with("vitral"))
        .map_or(line, |(_, rest)| rest)
        .trim();
    // What a device says, and the names devices give, are not the
    // program's own words: a line that holds them stands for no other
    // line. Each recognised line starts with its own words, but for the
    // one of a device that connected, which starts with its name; and what
    // a device reports comes after "link: ".
    if text.starts_with("link: ") {
        return other(text);
    }
    RECOGNISED
        .iter()
        .find_map(|recognise| recognise(text))
        .unwrap_or_else(|| other(text))
}

/// The address of the page the sender serves itself.
fn local_page(text: &str) -> Option<ProgramEvent> {
    let url = text
        .strip_prefix(log_lines::LOCAL_PAGE)
        .or_else(|| text.strip_prefix("open http"))?;
    let url = if url.starts_with("://") {
        format!("http{url}")
    } else {
        url.to_owned()
    };
    Some(ProgramEvent::LocalPage(first_word(&url)))
}

/// The pairing code a receiver shows: six digits, spaced or not.
fn shown_code(text: &str) -> Option<ProgramEvent> {
    let code = text
        .strip_prefix(log_lines::NEW_DEVICE)?
        .strip_prefix(log_lines::SHOW_CODE)?;
    let digits: String = code.chars().filter(char::is_ascii_digit).collect();
    (digits.len() == 6).then_some(ProgramEvent::ShowCode(digits))
}

/// A device that connected: "NAME (FINGERPRINT) connected ..., features:
/// ...". What follows the name is the sender's own words: the last
/// " connected " ends the name, whatever the name holds.
fn connected(text: &str) -> Option<ProgramEvent> {
    let (name, how) = text.rsplit_once(log_lines::CONNECTED)?;
    let (how, features) = how.split_once(log_lines::FEATURES).unwrap_or((how, ""));
    Some(ProgramEvent::Connected(Arrival {
        name: name_before_fingerprint(name),
        id: fingerprint(name),
        usb: how.contains(log_lines::OVER_USB),
        sound: features.split(',').any(|f| f.trim() == "opus"),
    }))
}

/// A device that left, named where the line names it.
fn left(text: &str) -> Option<ProgramEvent> {
    let left = [
        "screen stays until it comes back",
        "sender disconnected",
        "receiver closed the link",
        "receiver stopped answering",
    ];
    if !left.iter().any(|l| text.contains(l)) {
        return None;
    }
    // "Windows · Chrome: the receiver closed the link".
    let name = text
        .split_once(": ")
        .map(|(name, _)| name_before_fingerprint(name));
    Some(ProgramEvent::Left(name))
}

/// Whether the desktop lists its windows, where the line says.
fn windows(text: &str) -> Option<ProgramEvent> {
    let listed = if text.starts_with(log_lines::WINDOWS_LISTED) {
        true
    } else if text.starts_with(log_lines::WINDOWS_UNLISTED)
        || text.starts_with(log_lines::GNOME_UNLISTED)
    {
        false
    } else {
        return None;
    };
    Some(ProgramEvent::Windows {
        listed,
        text: text.to_owned(),
    })
}

/// The beginnings of lines about what sharing goes on without, which a word
/// such as "error" or "failed" in them does not make a problem: the
/// desktop's windows not listed or not moved, the computer's sound, which
/// goes on the link instead, or nowhere, and the screen's capture, tried
/// again until its monitor comes back or is removed.
const GOES_ON: [&str; 6] = [
    "KDE Plasma's windows are not listed",
    "the window list did not start",
    "Windows did not make ",
    "audio: none",
    "audio: the audio lane failed",
    "the screen capture cannot start again yet",
];

/// A line the window does not act on: a problem, or a line for the log.
fn other(text: &str) -> ProgramEvent {
    // What the computer did not take of a device's input (a touch, a key),
    // touch diagnostics ("0 failed ... 0 refused"), a refused elevated window
    // move, how links come and go, how the video follows the windows ("a
    // window moved; its whole copy failed", in older senders), or how what
    // moves is sent ("the link cannot carry it exactly"): for the log, not a
    // sharing problem.
    if text.starts_with("input: ")
        || text.starts_with("touch: ")
        || text.starts_with("link: ")
        || text.starts_with("windows: ")
        || text.starts_with("motion: ")
        || (text.starts_with("window ")
            && (text.contains("did not go to") || text.contains("cannot come here")))
        || GOES_ON.iter().any(|start| text.starts_with(start))
        // A device's display removed once it left, which Windows may already
        // have removed ("not found"): the display is gone either way.
        || text.contains(" could not be removed (")
        || text.starts_with("make_primary(")
    {
        return ProgramEvent::Log(text.to_owned());
    }
    // A video encoder that gave way to another codec: no problem.
    if text.contains("videos go as ") {
        return ProgramEvent::Log(text.to_owned());
    }
    // No encoder started: a problem, whatever words the system's codec
    // gave for it.
    if text.starts_with("the video area is sent without video encoding") {
        return ProgramEvent::Problem(text.to_owned());
    }
    let problems = [
        "already in use",
        "refused",
        "failed",
        "error",
        "cannot",
        "not found",
    ];
    if problems.iter().any(|p| text.to_lowercase().contains(p)) {
        return ProgramEvent::Problem(text.to_owned());
    }
    ProgramEvent::Log(text.to_owned())
}

/// What the sender says of the sound, after "audio: ", if it says where it
/// plays or that a device cannot have it.
fn sound(text: &str) -> Option<ProgramEvent> {
    if text == "plays nowhere" {
        return Some(ProgramEvent::Sound(SoundAt::Nowhere));
    }
    if let Some(on) = text.strip_prefix("plays on ") {
        return fingerprint(on).map(|id| ProgramEvent::Sound(SoundAt::Plays(id)));
    }
    if let Some(on) = text.strip_prefix("muted on ") {
        return fingerprint(on).map(|id| ProgramEvent::Sound(SoundAt::Muted(id)));
    }
    let device = text.strip_prefix("device ")?;
    let id = device.strip_suffix(" has no link that takes sound")?;
    Some(ProgramEvent::NoSound(id.trim().to_owned()))
}

fn after<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    text.find(marker).map(|i| &text[i + marker.len()..])
}

fn first_word(text: &str) -> String {
    text.split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// "iPad · Safari (1b87-109f-cfbd-0752)" without its fingerprint.
/// The device's fingerprint after its name, "Android · Chrome
/// (03d8-074a-1820-d4e1)", which names it to the sender.
fn fingerprint(text: &str) -> Option<String> {
    let (_, rest) = text.rsplit_once(" (")?;
    let id = rest.strip_suffix(')')?;
    let well_formed = !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    well_formed.then(|| id.to_owned())
}

fn name_before_fingerprint(text: &str) -> String {
    let name = text.split(" (").next().unwrap_or(text);
    name.trim().to_owned()
}

/// The numbers of a statistics line: "30 frames/s, …, 1.52 Mbit/s, …, round
/// trip p50 15.0 ms" (vitral-display) or "video 60 fps 1.50 Mbit/s round trip
/// p50 15.0 ms" (vitral-demo).
fn stats(text: &str) -> Stats {
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter(|w| !w.is_empty())
        .collect();
    let number_before = |unit: &str| {
        words
            .iter()
            .position(|w| *w == unit)
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| words[i].parse::<f32>().ok())
    };
    let round_trip = words
        .windows(4)
        .find(|w| w[0] == "trip" && w[1] == "p50" && w[3] == "ms")
        .and_then(|w| w[2].parse().ok());
    Stats {
        fps: number_before("frames/s")
            .or_else(|| number_before("fps"))
            .unwrap_or(0.0),
        changed: number_before("changed"),
        mbit: number_before("Mbit/s").unwrap_or(0.0),
        round_trip_ms: round_trip.unwrap_or(0.0),
    }
}

#[cfg(test)]
mod tests;
