// SPDX-License-Identifier: AGPL-3.0-only
//! The problems the programs report, as what the user can understand and
//! act on: each line a program writes about a problem is recognized as one
//! of a few kinds, which the window says plainly in its language
//! ([`crate::texts::Troubles`]), with the program's own words below, small.

use crate::texts::Troubles;

/// A kind of problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// Another program, often another copy of Vitral, holds the port.
    PortInUse,
    /// No graphics card could code the video: it goes uncoded.
    Uncoded,
    /// The graphics card chosen could not code the video; this one does.
    StandIn(String),
    /// The system's screen capture could not start; the screen is read
    /// another, slower way.
    CaptureSlow,
    /// The other computer could not be reached.
    Unreachable,
    /// The extra screens did not answer: the main monitor is mirrored.
    NoExtend,
    /// The extra screen went while it showed: Windows stopped its driver.
    ScreenLost,
    /// A device tried to pair and did not finish.
    Refused,
    /// Anything else.
    Other,
}

impl Trouble {
    /// The kind of problem a program's line describes.
    pub fn of(text: &str) -> Self {
        let lower = text.to_lowercase();
        let has = |parts: &[&str]| parts.iter().any(|p| lower.contains(p));
        if let Some(rest) = after(text, "videos are coded by ") {
            // "Intel® Quick Sync Video H.264 Encoder MFT instead": the card.
            let card = rest.trim_end_matches(" instead");
            let card = card.split(" H.264").next().unwrap_or(card).trim();
            return Trouble::StandIn(card.to_owned());
        }
        if has(&["already in use", "address in use", "10048"]) {
            Trouble::PortInUse
        } else if has(&[
            "without video encoding",
            "no video encoder found",
            "video encoders cannot start",
        ]) {
            Trouble::Uncoded
        } else if has(&["cannot extend the desktop"]) {
            Trouble::NoExtend
        } else if has(&["the monitor is gone"]) {
            Trouble::ScreenLost
        } else if has(&["screen capture cannot start"]) {
            Trouble::CaptureSlow
        } else if lower.starts_with("refused") || has(&["pairing failed", "wrong code"]) {
            Trouble::Refused
        } else if has(&[
            "connection refused",
            "10061",
            "timed out",
            "unreachable",
            "no route",
        ]) {
            Trouble::Unreachable
        } else {
            Trouble::Other
        }
    }

    /// What to say: a title, and what happened or what to do.
    pub fn words(&self, texts: &Troubles) -> (String, String) {
        let (title, body) = match self {
            Trouble::PortInUse => texts.port_in_use,
            Trouble::Uncoded => texts.uncoded,
            Trouble::StandIn(card) => {
                let (title, body) = texts.stand_in;
                return (title.to_owned(), body.replace("{card}", card));
            }
            Trouble::CaptureSlow => texts.capture_slow,
            Trouble::Unreachable => texts.unreachable,
            Trouble::NoExtend => texts.no_extend,
            Trouble::ScreenLost => texts.screen_lost,
            Trouble::Refused => texts.refused,
            Trouble::Other => texts.other,
        };
        (title.to_owned(), body.to_owned())
    }

    /// True if repairing the extra screens' driver mends it.
    pub fn repairable(&self) -> bool {
        matches!(self, Trouble::NoExtend | Trouble::ScreenLost)
    }

    /// True if the video goes uncoded because of it.
    pub fn uncoded(&self) -> bool {
        *self == Trouble::Uncoded
    }
}

fn after<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    text.find(marker).map(|i| &text[i + marker.len()..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_recognized() {
        let cases = [
            (
                "the video area is sent without video encoding: video codec: NVIDIA H.264 \
                 Encoder MFT: starting the encoder: Error (0x8000FFFF)",
                Trouble::Uncoded,
            ),
            // NVIDIA's driver updated without a restart, on Linux.
            (
                "the video area is sent without video encoding: video codec: nvh264enc: \
                 no property \"name\" in element \"nvh264enc\"",
                Trouble::Uncoded,
            ),
            (
                "the graphics card's video encoders cannot start (nvh264enc, nvh265enc): the \
                 system lists them, but they do not load; after a driver update, restarting \
                 the computer usually fixes this",
                Trouble::Uncoded,
            ),
            (
                "the encoder asked for cannot start (NVIDIA H.264 Encoder MFT: x); videos \
                 are coded by Intel® Quick Sync Video H.264 Encoder MFT instead",
                Trouble::StandIn("Intel® Quick Sync Video".into()),
            ),
            (
                "cannot listen on 0.0.0.0:7421: Only one usage of each socket address \
                 (os error 10048)",
                Trouble::PortInUse,
            ),
            (
                "the system's screen capture cannot start (x); reading the screen 60 \
                 times a second instead",
                Trouble::CaptureSlow,
            ),
            (
                "cannot connect to 192.168.1.4:7420: Connection refused (os error 111)",
                Trouble::Unreachable,
            ),
            (
                "cannot extend the desktop, so it is mirrored: extending needs the virtual \
                 display driver, which is not listening (os error 2)",
                Trouble::NoExtend,
            ),
            (
                "the system's screen capture cannot start (the monitor is gone); reading \
                 the screen 120 times a second instead",
                Trouble::ScreenLost,
            ),
            ("refused: the pairing was not confirmed", Trouble::Refused),
            ("something else failed", Trouble::Other),
        ];
        for (line, trouble) in cases {
            assert_eq!(Trouble::of(line), trouble, "{line}");
        }
    }

    #[test]
    fn every_language_names_the_card() {
        for language in crate::texts::Language::ALL {
            let texts = &language.texts().troubles;
            let (_, body) = Trouble::StandIn("Intel".into()).words(texts);
            assert!(body.contains("Intel"), "{language:?}");
        }
    }
}
