// SPDX-License-Identifier: AGPL-3.0-only
//! Which graphics card draws Vitral's virtual displays, and which codes
//! their video: plain values that `crate::adapter` and `crate::video` read
//! from the system, so that the choice is tested on every system.
//!
//! The pictures of a virtual display go this way: the system composes the
//! display on the card the display driver names (its render adapter); the
//! screen capture hands them over on the card of the sender's own Direct3D
//! device, the first card the system lists to the sender, which follows the
//! program's graphics preference; the sender reads them into memory and
//! converts them there; the encoder takes them from memory. So the one copy
//! from one card to another is the one between the composition and the
//! capture, and none is made where the same card does both. The application
//! asks for the encoder's card as the sender's graphics preference (it
//! writes both together), so that card also records.
//!
//! The capture's card therefore draws the displays. Where it is also the
//! card that shows the desktop (one card, a laptop on battery, a computer
//! with no preference), nothing changes: that card draws, records and, with
//! its own encoder, codes. Where it is a dedicated card, the card that shows
//! the desktop no longer composes the virtual displays nor copies them to
//! another card.

/// A graphics card, as the system lists it to this program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// Its LUID: low and high parts.
    pub luid: (u32, i32),
    /// Its name, as the system describes it (`Intel(R) UHD Graphics`).
    pub name: String,
    /// It has a monitor of its own: it shows the desktop.
    pub shows: bool,
    /// The names of its hardware video encoders.
    pub encoders: Vec<String>,
}

/// Why a card draws the displays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// The capture's card, which also shows the desktop.
    RecordsAndShows,
    /// The capture's card, which shows no monitor: the card that shows the
    /// desktop is spared.
    Records,
}

/// The cards chosen, by their place in the list given to [`choose`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    /// The card that draws the virtual displays.
    pub render: usize,
    /// Why.
    pub reason: Reason,
    /// The card whose encoder is tried first, if any card has one that is
    /// wanted: as `crate::video` orders them, cards that show the desktop
    /// first, each kind in the system's order.
    pub encode: Option<usize>,
    /// The first card that shows the desktop, if any does.
    pub shows: Option<usize>,
}

/// The cards for `cards`, hardware ones in the order the system lists them
/// to this program, the capture's card first; `wanted` says whether an
/// encoder's name is the one asked for (`VITRAL_VIDEO_ENCODER`). `None`
/// where there is no card: the driver is then told nothing, and the system
/// chooses.
pub fn choose(cards: &[Card], wanted: impl Fn(&str) -> bool) -> Option<Choice> {
    let render = 0;
    let first = cards.get(render)?;
    let shows = cards.iter().position(|c| c.shows);
    let reason = if first.shows {
        Reason::RecordsAndShows
    } else {
        Reason::Records
    };
    let encodes = |c: &Card| c.encoders.iter().any(|e| wanted(e));
    let showing = cards.iter().enumerate().filter(|(_, c)| c.shows);
    let others = cards.iter().enumerate().filter(|(_, c)| !c.shows);
    let encode = showing
        .chain(others)
        .find(|(_, c)| encodes(c))
        .map(|(index, _)| index);
    Some(Choice {
        render,
        reason,
        encode,
        shows,
    })
}

/// The one line the sender logs about the cards `choice` names in `cards`.
pub fn described(cards: &[Card], choice: &Choice) -> String {
    let name = |index: usize| cards.get(index).map_or("?", |c| c.name.as_str());
    let render = name(choice.render);
    let why = match choice.reason {
        Reason::RecordsAndShows => "the card that records them and shows the desktop".to_owned(),
        Reason::Records => match choice.shows {
            Some(shows) => format!(
                "the card that records them; {} shows the desktop",
                name(shows)
            ),
            None => "the card that records them".to_owned(),
        },
    };
    let encode = match choice.encode {
        Some(index) if index == choice.render => format!("video is coded on {render} too"),
        Some(index) => format!("video is coded on {}", name(index)),
        None => "no graphics card has the encoder asked for".to_owned(),
    };
    format!("graphics cards: the virtual displays are drawn by {render}, {why}; {encode}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, low: u32, shows: bool, encoders: &[&str]) -> Card {
        Card {
            luid: (low, 0),
            name: name.into(),
            shows,
            encoders: encoders.iter().map(|&e| e.to_owned()).collect(),
        }
    }

    fn intel() -> Card {
        card(
            "Intel(R) UHD Graphics",
            1,
            true,
            &["Intel® Quick Sync Video H.264 Encoder MFT"],
        )
    }

    fn nvidia() -> Card {
        card(
            "NVIDIA GeForce RTX 3050 Laptop GPU",
            2,
            false,
            &["NVIDIA H.264 Encoder MFT"],
        )
    }

    fn named(part: &'static str) -> impl Fn(&str) -> bool {
        move |name| name.to_lowercase().contains(part)
    }

    #[test]
    fn a_laptop_that_prefers_its_dedicated_card_draws_and_codes_there() {
        // The application asked for NVIDIA: listed first to the sender.
        let cards = [nvidia(), intel()];
        let choice = choose(&cards, named("nvidia")).unwrap();
        assert_eq!(choice.render, 0);
        assert_eq!(choice.reason, Reason::Records);
        assert_eq!(choice.encode, Some(0));
        assert_eq!(choice.shows, Some(1));
        let line = described(&cards, &choice);
        assert!(line.contains("drawn by NVIDIA GeForce RTX 3050 Laptop GPU"));
        assert!(line.contains("Intel(R) UHD Graphics shows the desktop"));
        assert!(line.contains("coded on NVIDIA GeForce RTX 3050 Laptop GPU too"));
    }

    #[test]
    fn a_laptop_on_battery_keeps_its_built_in_card() {
        // No preference: the built-in card is listed first, and shows.
        let cards = [intel(), nvidia()];
        let choice = choose(&cards, |_| true).unwrap();
        assert_eq!(choice.render, 0);
        assert_eq!(choice.reason, Reason::RecordsAndShows);
        assert_eq!(choice.encode, Some(0));
        assert!(described(&cards, &choice).contains("records them and shows the desktop"));
    }

    #[test]
    fn one_card_does_everything() {
        let cards = [intel()];
        let choice = choose(&cards, |_| true).unwrap();
        assert_eq!(
            choice,
            Choice {
                render: 0,
                reason: Reason::RecordsAndShows,
                encode: Some(0),
                shows: Some(0),
            }
        );
    }

    #[test]
    fn the_encoder_may_be_on_another_card_than_the_one_that_draws() {
        // A preference for the dedicated card set in Windows' settings, and
        // no encoder named: the encoders of the card that shows come first.
        let cards = [nvidia(), intel()];
        let choice = choose(&cards, |_| true).unwrap();
        assert_eq!(choice.render, 0);
        assert_eq!(choice.encode, Some(1));
        assert!(described(&cards, &choice).contains("coded on Intel(R) UHD Graphics"));
        // A card with no encoder of its own.
        let bare = [card("Basic card", 3, true, &[]), nvidia()];
        let choice = choose(&bare, |_| true).unwrap();
        assert_eq!((choice.render, choice.encode), (0, Some(1)));
    }

    #[test]
    fn without_a_card_or_an_encoder_nothing_is_claimed() {
        assert_eq!(choose(&[], |_| true), None);
        let cards = [intel()];
        let choice = choose(&cards, named("nvidia")).unwrap();
        assert_eq!(choice.encode, None);
        assert!(described(&cards, &choice).contains("no graphics card has the encoder"));
        // A dedicated card alone, no monitor listed (a remote session).
        let cards = [nvidia()];
        let choice = choose(&cards, |_| true).unwrap();
        assert_eq!((choice.reason, choice.shows), (Reason::Records, None));
        assert!(
            described(&cards, &choice).ends_with("coded on NVIDIA GeForce RTX 3050 Laptop GPU too")
        );
    }
}
