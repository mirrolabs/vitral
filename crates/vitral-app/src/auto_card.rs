// SPDX-License-Identifier: AGPL-3.0-only
//! The graphics card Automatic mode asks for when sharing starts, on a
//! computer with more than one: the dedicated card when plugged in, so that
//! the card that shows the desktop neither draws nor codes the virtual
//! displays; the built-in card on battery, which uses less power. Either is
//! asked for explicitly (`gpu_preference`, `VITRAL_VIDEO_ENCODER`), so the
//! sender draws, records and codes on the card chosen here, whatever
//! Windows' own default. A computer with one card leaves the choice to
//! Windows.
//!
//! The choice depends only on the vendors of the cards found and on the
//! power: not on the order in which the cards are listed, nor on the
//! monitors.

use crate::gpus::{self, Gpu};

/// The computer's power, as read when sharing starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Power {
    /// On battery: Windows' AC line status 0.
    Battery,
    /// Plugged in: AC line status 1.
    Plugged,
    /// Not known: AC line status 255 (Windows reports it while it counts
    /// the batteries again, as after a start), a value Windows does not
    /// define, or none read. Taken as plugged in: a computer on battery
    /// reports 0.
    Unknown(Option<u8>),
}

impl Power {
    /// The power for Windows' AC line status, if one was read.
    pub fn from_ac_line(status: Option<u8>) -> Self {
        match status {
            Some(0) => Power::Battery,
            Some(1) => Power::Plugged,
            other => Power::Unknown(other),
        }
    }

    /// True only on battery.
    pub fn on_battery(self) -> bool {
        self == Power::Battery
    }

    /// The power as read, for the log.
    pub fn described(self) -> String {
        match self {
            Power::Battery => "on battery (AC line status 0)".to_owned(),
            Power::Plugged => "plugged in (AC line status 1)".to_owned(),
            Power::Unknown(Some(status)) => {
                format!("unknown (AC line status {status}), taken as plugged in")
            }
            Power::Unknown(None) => "not read, taken as plugged in".to_owned(),
        }
    }
}

/// Why Automatic mode chose as it did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// Plugged in, or power unknown: the dedicated card.
    Plugged,
    /// On battery: the built-in card.
    Battery,
    /// No card's encoders were listed: Windows chooses.
    NoneListed,
    /// One card encodes here: Windows chooses.
    OneCard,
    /// Several cards, none of them dedicated: Windows chooses.
    NoDedicated,
    /// Not Automatic: the card set in the window.
    Set,
}

/// What Automatic mode chose among the cards found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice<'a> {
    /// The card asked for; `None` leaves the choice to Windows.
    pub card: Option<&'a Gpu>,
    pub why: Why,
}

/// The card Automatic mode asks for among `found`, the cards whose
/// encoders the sender lists, with the computer's `power`.
pub fn choose(found: &[Gpu], power: Power) -> Choice<'_> {
    let (card, why) = match found.len() {
        0 => (None, Why::NoneListed),
        1 => (None, Why::OneCard),
        _ => match dedicated(found) {
            None => (None, Why::NoDedicated),
            Some(dedicated) if power.on_battery() => (built_in(found, dedicated), Why::Battery),
            Some(dedicated) => (Some(dedicated), Why::Plugged),
        },
    };
    Choice { card, why }
}

/// The dedicated card among `found`, on a computer with more than one:
/// NVIDIA's beside any other, or AMD's beside Intel's.
pub fn dedicated(found: &[Gpu]) -> Option<&Gpu> {
    if found.len() < 2 {
        return None;
    }
    let of = |vendor: &str| found.iter().find(|g| g.value.eq_ignore_ascii_case(vendor));
    of("nvidia")
        .or_else(|| of("nv"))
        .or_else(|| of("intel").and(of("amd")))
}

/// The built-in card beside `dedicated`: Intel's, else AMD's, else
/// VA-API's (Intel or AMD under GStreamer).
pub fn built_in<'a>(found: &'a [Gpu], dedicated: &Gpu) -> Option<&'a Gpu> {
    ["intel", "amd", "va"].iter().find_map(|vendor| {
        found
            .iter()
            .find(|g| *g != dedicated && g.value.eq_ignore_ascii_case(vendor))
    })
}

/// True if a card the system lists (`adapters`, by name) is of a vendor
/// whose encoders are missing from `found`: the encoders were listed before
/// that card's driver was ready, or the card has none.
pub fn missing(found: &[Gpu], adapters: &[String]) -> bool {
    adapters
        .iter()
        .map(|name| gpus::card(name).value)
        .filter(|vendor| ["nvidia", "intel", "amd"].contains(&vendor.as_str()))
        .any(|vendor| !found.iter().any(|g| g.value == vendor))
}

/// The one line said when sharing starts: the power as
/// read, the cards the system lists, the cards whose encoders were listed,
/// and the card chosen and why. `pending` says that the encoders were still
/// being listed when sharing started.
pub fn described(
    choice: &Choice<'_>,
    power: Power,
    adapters: &[String],
    found: &[Gpu],
    pending: bool,
) -> String {
    let list = |names: Vec<&str>| {
        if names.is_empty() {
            "none".to_owned()
        } else {
            names.join(", ")
        }
    };
    let cards = list(adapters.iter().map(String::as_str).collect());
    let mut encoders = list(found.iter().map(|g| g.label.as_str()).collect());
    if pending {
        encoders.push_str(" (still being listed)");
    }
    let chosen = match (choice.card, choice.why) {
        (Some(card), Why::Plugged) => format!("{}, the dedicated card, as plugged in", card.label),
        (Some(card), Why::Battery) => format!("{}, the built-in card, as on battery", card.label),
        (Some(card), _) => format!("{}, as set in the window", card.label),
        (None, Why::Battery) => "none, as no built-in card encodes: Windows chooses".to_owned(),
        (_, Why::NoneListed) => {
            "none, as no card's encoders are listed: Windows chooses".to_owned()
        }
        (_, Why::OneCard) => "none, as one card encodes: Windows chooses".to_owned(),
        (_, _) => "none, as no card is dedicated: Windows chooses".to_owned(),
    };
    format!(
        "graphics card: power {}; cards {cards}; encoders of {encoders}; chosen {chosen}",
        power.described()
    )
}

#[cfg(test)]
mod tests;
