// SPDX-License-Identifier: AGPL-3.0-only
//! The automatic choice of graphics card, for the power and the cards found.

use super::*;
use crate::gpus::cards;

const INTEL: &str = "Intel® Quick Sync Video H.264 Encoder MFT";
const NVIDIA: &str = "NVIDIA H.264 Encoder MFT";
const AMD: &str = "AMD H.264 Hardware MFT Encoder";

fn found(encoders: &[&str]) -> Vec<Gpu> {
    cards(&encoders.iter().map(|&e| e.to_owned()).collect::<Vec<_>>())
}

fn chosen(found: &[Gpu], power: Power) -> (Option<&str>, Why) {
    let choice = choose(found, power);
    (choice.card.map(|g| g.value.as_str()), choice.why)
}

#[test]
fn only_a_status_of_zero_is_battery() {
    assert_eq!(Power::from_ac_line(Some(0)), Power::Battery);
    assert_eq!(Power::from_ac_line(Some(1)), Power::Plugged);
    assert_eq!(Power::from_ac_line(Some(255)), Power::Unknown(Some(255)));
    assert_eq!(Power::from_ac_line(None), Power::Unknown(None));
    assert!(Power::Battery.on_battery());
    assert!(!Power::Plugged.on_battery());
    assert!(!Power::Unknown(Some(255)).on_battery());
    assert!(!Power::Unknown(None).on_battery());
}

#[test]
fn a_laptop_plugged_in_or_of_unknown_power_takes_its_dedicated_card() {
    let laptop = found(&[INTEL, NVIDIA]);
    for power in [
        Power::Plugged,
        Power::Unknown(Some(255)),
        Power::Unknown(None),
    ] {
        assert_eq!(chosen(&laptop, power), (Some("nvidia"), Why::Plugged));
    }
    let intel_amd = found(&[INTEL, AMD]);
    assert_eq!(
        chosen(&intel_amd, Power::Plugged),
        (Some("amd"), Why::Plugged)
    );
    let amd_nvidia = found(&[AMD, NVIDIA]);
    assert_eq!(
        chosen(&amd_nvidia, Power::Plugged),
        (Some("nvidia"), Why::Plugged)
    );
}

#[test]
fn a_laptop_on_battery_asks_for_its_built_in_card() {
    let laptop = found(&[INTEL, NVIDIA]);
    assert_eq!(
        chosen(&laptop, Power::Battery),
        (Some("intel"), Why::Battery)
    );
    let amd_nvidia = found(&[AMD, NVIDIA]);
    assert_eq!(
        chosen(&amd_nvidia, Power::Battery),
        (Some("amd"), Why::Battery)
    );
    let intel_amd = found(&[AMD, INTEL]);
    assert_eq!(
        chosen(&intel_amd, Power::Battery),
        (Some("intel"), Why::Battery)
    );
    // The built-in card is asked for the way Windows' settings do.
    let card = choose(&laptop, Power::Battery).card;
    assert_eq!(
        crate::gpu_preference::Preference::for_card(card, &laptop),
        Some(crate::gpu_preference::Preference::PowerSaving)
    );
}

#[test]
fn the_order_of_the_cards_does_not_change_the_choice() {
    let one = found(&[INTEL, NVIDIA]);
    let other = found(&[NVIDIA, INTEL]);
    for power in [Power::Plugged, Power::Battery, Power::Unknown(Some(255))] {
        assert_eq!(chosen(&one, power), chosen(&other, power));
    }
    let three = found(&[AMD, INTEL, NVIDIA]);
    let reversed = found(&[NVIDIA, INTEL, AMD]);
    assert_eq!(
        chosen(&three, Power::Plugged),
        (Some("nvidia"), Why::Plugged)
    );
    assert_eq!(
        chosen(&reversed, Power::Plugged),
        (Some("nvidia"), Why::Plugged)
    );
    assert_eq!(
        chosen(&three, Power::Battery),
        (Some("intel"), Why::Battery)
    );
    assert_eq!(
        chosen(&reversed, Power::Battery),
        (Some("intel"), Why::Battery)
    );
}

#[test]
fn with_one_card_or_none_windows_chooses() {
    assert_eq!(chosen(&[], Power::Plugged), (None, Why::NoneListed));
    let intel = found(&[INTEL]);
    assert_eq!(chosen(&intel, Power::Plugged), (None, Why::OneCard));
    assert_eq!(chosen(&intel, Power::Battery), (None, Why::OneCard));
    // Two cards, neither dedicated.
    let two = found(&[INTEL, "Some Card H.264 Encoder"]);
    assert_eq!(chosen(&two, Power::Plugged), (None, Why::NoDedicated));
}

#[test]
fn the_cards_of_gstreamer_are_chosen_alike() {
    let linux = found(&["vah264enc", "nvh264enc"]);
    assert_eq!(
        chosen(&linux, Power::Unknown(None)),
        (Some("nv"), Why::Plugged)
    );
    assert_eq!(chosen(&linux, Power::Battery), (Some("va"), Why::Battery));
}

#[test]
fn a_card_whose_encoders_were_not_listed_is_missing() {
    let adapters = [
        "Intel(R) UHD Graphics".to_owned(),
        "NVIDIA GeForce RTX 3050 Laptop GPU".to_owned(),
    ];
    // Listed before the dedicated card's driver was ready.
    assert!(missing(&found(&[INTEL]), &adapters));
    assert!(missing(&[], &adapters));
    assert!(!missing(&found(&[NVIDIA, INTEL]), &adapters));
    // A card of a vendor not known here is not waited for.
    assert!(!missing(&[], &["Some Display Adapter".to_owned()]));
    assert!(!missing(&found(&[INTEL]), &[]));
}

#[test]
fn the_line_says_the_power_the_cards_and_the_choice() {
    let adapters = [
        "Intel(R) UHD Graphics".to_owned(),
        "NVIDIA GeForce RTX 3050 Laptop GPU".to_owned(),
    ];
    let laptop = found(&[INTEL, NVIDIA]);
    let power = Power::Unknown(Some(255));
    let line = described(&choose(&laptop, power), power, &adapters, &laptop, false);
    assert_eq!(
        line,
        "graphics card: power unknown (AC line status 255), taken as plugged in; \
         cards Intel(R) UHD Graphics, NVIDIA GeForce RTX 3050 Laptop GPU; \
         encoders of Intel, NVIDIA; chosen NVIDIA, the dedicated card, as plugged in"
    );
    let line = described(&choose(&[], power), power, &[], &[], true);
    assert!(line.contains("cards none; encoders of none (still being listed)"));
    assert!(line.ends_with("no card's encoders are listed: Windows chooses"));
    let line = described(
        &choose(&laptop, Power::Battery),
        Power::Battery,
        &adapters,
        &laptop,
        false,
    );
    assert!(line.contains("power on battery (AC line status 0)"));
    assert!(line.ends_with("chosen Intel, the built-in card, as on battery"));
    let set = Choice {
        card: laptop.first(),
        why: Why::Set,
    };
    let line = described(&set, Power::Plugged, &adapters, &laptop, false);
    assert!(line.ends_with("chosen Intel, as set in the window"));
}
