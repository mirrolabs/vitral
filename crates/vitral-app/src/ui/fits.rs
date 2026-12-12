// SPDX-License-Identifier: AGPL-3.0-only
//! Every language's words fit their places: the names of a device's
//! settings before their choices, and the choices of a row within a device's
//! card. Measured with Geist, which draws every language in Latin or
//! Cyrillic letters; the others, set in the system's fonts, are short.

use eframe::egui::{Context, RawInput, Ui};

use crate::fonts::Script;
use crate::texts::{caps, Language, Texts};
use crate::theme;
use crate::ui::{choices, widgets};

/// Runs `measure` in a pass of a window with the window's fonts.
fn measured<R>(measure: impl FnOnce(&mut Ui) -> R) -> R {
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut measure = Some(measure);
    let mut result = None;
    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        if let Some(measure) = measure.take() {
            result = Some(measure(ui));
        }
    });
    // No painter takes the font's pictures.
    output.textures_delta.clear();
    result.expect("measured")
}

/// The languages Geist draws whole.
fn in_geist() -> impl Iterator<Item = Language> {
    Language::ALL
        .into_iter()
        .filter(|l| Script::of(*l).is_none())
}

fn width(ui: &Ui, text: String, font: eframe::egui::FontId) -> f32 {
    let galley = ui.painter().layout_no_wrap(text, font, theme::DIM);
    galley.size().x
}

#[test]
fn the_names_of_a_devices_settings_fit_before_their_choices() {
    let names = |t: &Texts| {
        [
            t.device_screen,
            t.refresh,
            t.monitor,
            t.sound,
            t.sound_allowed,
            t.cursor_size,
            t.size,
        ]
    };
    measured(|ui| {
        for language in in_geist() {
            for name in names(language.texts()) {
                let wide = width(ui, caps(name), theme::label(11.0));
                assert!(
                    wide > 0.0 && wide <= choices::NAMES - 8.0,
                    "{language:?}: {name} is {wide} wide"
                );
            }
        }
    });
}

#[test]
fn the_choices_of_a_devices_settings_fit_its_card() {
    // The narrowest card: the share screen's column of devices in the
    // smallest window, less the card's room inside.
    let card = 460.0;
    measured(|ui| {
        for language in in_geist() {
            let t = language.texts();
            for options in [
                [t.new_screen, t.same_screen],
                [t.refresh_standard, t.refresh_smooth],
                [t.on, t.off],
            ] {
                let wide: f32 = options.iter().map(|o| widgets::segment_width(ui, o)).sum();
                assert!(
                    choices::NAMES + wide <= card,
                    "{language:?}: {options:?} is {wide} wide"
                );
            }
        }
    });
}
