// SPDX-License-Identifier: AGPL-3.0-only
//! The rows of a device's settings ([`super::settings`]), each with its
//! name on the left and its choices from a column shared by all rows: what
//! the device shows (a new screen, or the same as the computer's), which
//! monitor it mirrors where the computer has several, where the sound
//! plays and whether the device may play it.

use eframe::egui::{Align, CursorIcon, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};

use crate::monitors::Monitor;
use crate::share::Sound;
use crate::texts::Texts;
use crate::theme;
use crate::ui::{align, blocks, icons, widgets};

/// The height of a row.
pub(super) const ROW: f32 = 48.0;
/// The width of the rows' names: where their choices start.
pub(super) const NAMES: f32 = 128.0;
/// The longest name of a monitor shown, in characters.
const LABEL: usize = 20;

/// Where a row's choices start.
pub(super) fn choices_at(row: Rect) -> f32 {
    row.left() + NAMES
}

/// What the device shows: "New screen" (a monitor of its own) or "Same as
/// my screen". Returns the one clicked, true for the same.
pub(super) fn screen(ui: &mut Ui, texts: &Texts, row: Rect, mirror: bool) -> Option<bool> {
    caption(ui, row, texts.device_screen);
    let options = [(false, texts.new_screen), (true, texts.same_screen)];
    segmented(ui, row, mirror, &options)
}

/// How many pictures a second the device's own monitor runs at: 60, which
/// costs the computer's graphics card least, or smooth, 120 where the
/// device's screen shows as many. Returns the one clicked, true for smooth.
pub(super) fn refresh(ui: &mut Ui, texts: &Texts, row: Rect, smooth: bool) -> Option<bool> {
    caption(ui, row, texts.refresh);
    let options = [
        (false, texts.refresh_standard),
        (true, texts.refresh_smooth),
    ];
    segmented(ui, row, smooth, &options)
}

/// Which of `monitors` the device mirrors: `current`, by its identity, or
/// else the primary one, which the senders show when none is named.
/// Returns the identity of the one clicked.
pub(super) fn monitor(
    ui: &mut Ui,
    texts: &Texts,
    row: Rect,
    monitors: &[Monitor],
    current: Option<&str>,
) -> Option<String> {
    caption(ui, row, texts.monitor);
    let shown = shown_monitor(monitors, current);
    let labels: Vec<String> = monitors
        .iter()
        .map(|m| shorten(&m.label(texts.monitor), LABEL))
        .collect();
    let options: Vec<(usize, &str)> = labels.iter().map(String::as_str).enumerate().collect();
    let clicked = segmented(ui, row, shown, &options)?;
    monitors.get(clicked).map(|m| m.id.clone())
}

/// The place in `monitors` of the one a device mirrors: `current`, else
/// the primary, else the first.
pub(super) fn shown_monitor(monitors: &[Monitor], current: Option<&str>) -> usize {
    current
        .and_then(|id| monitors.iter().position(|m| m.id == id))
        .or_else(|| monitors.iter().position(|m| m.primary))
        .unwrap_or(0)
}

/// What the sound rows give: "Play sound here" clicked, and the switch
/// turned on or off.
#[derive(Debug, Default, PartialEq)]
pub(super) struct SoundChosen {
    pub play_here: bool,
    pub on: Option<bool>,
}

/// What the sound row shows, from where the sound is for this device
/// (`sound`), whether its link takes it (`takes`) and whether it may play
/// it (`on`).
#[derive(Debug, PartialEq, Eq)]
pub(super) enum SoundRow {
    /// It plays here: the speaker, and so said.
    Plays,
    /// The button that has it play here.
    Offer,
    /// Something that keeps it from playing here, said.
    Said(Why),
}

/// Why the sound cannot play on a device.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Why {
    NoSound,
    SwitchedOff,
}

pub(super) fn sound_row((sound, takes, on): (Option<Sound>, bool, bool)) -> SoundRow {
    match (takes, on, sound) {
        (false, _, _) => SoundRow::Said(Why::NoSound),
        (true, false, _) => SoundRow::Said(Why::SwitchedOff),
        (true, true, Some(Sound::Plays)) => SoundRow::Plays,
        (true, true, _) => SoundRow::Offer,
    }
}

/// The sound, in the settings: where it plays, or the button that has it
/// play on this device; true when that is clicked.
pub(super) fn sound_here(
    ui: &mut Ui,
    texts: &Texts,
    row: Rect,
    id: Id,
    sound: (Option<Sound>, bool, bool),
) -> bool {
    caption(ui, row, texts.sound);
    let at = Pos2::new(choices_at(row), row.center().y);
    let painter = ui.painter();
    let said = |text: &str, color| {
        align::text(painter, at, Align::Min, text, theme::text(14.0), color);
    };
    match sound_row(sound) {
        SoundRow::Plays => {
            // The speaker's blocks from the column's edge; the words as
            // far from them as in a line of news.
            blocks::from_left(painter, &icons::SPEAKER, at, 1.0, theme::WHITE);
            align::text(
                painter,
                at + eframe::egui::vec2(super::news::TEXT_AT, 0.0),
                Align::Min,
                texts.sound_here,
                theme::text(14.0),
                theme::WHITE,
            );
            false
        }
        SoundRow::Said(Why::NoSound) => {
            said(texts.sound_none, theme::DIM);
            false
        }
        SoundRow::Said(Why::SwitchedOff) => {
            said(texts.sound_off_here, theme::DIM);
            false
        }
        SoundRow::Offer => action(ui, at, id.with("play here"), texts.play_here),
    }
}

/// Whether the device may play the sound at all: On and Off.
pub(super) fn sound_switch(ui: &mut Ui, texts: &Texts, row: Rect, on: bool) -> Option<bool> {
    caption(ui, row, texts.sound_allowed);
    let switch = [(true, texts.on), (false, texts.off)];
    segmented(ui, row, on, &switch)
}

/// A row's name, in mono capitals, its capitals centred on the row.
pub(super) fn caption(ui: &Ui, row: Rect, name: &str) {
    align::text(
        ui.painter(),
        row.left_center(),
        Align::Min,
        &crate::texts::caps(name),
        theme::label(11.0),
        theme::DIM,
    );
}

/// Options side by side from the row's column of choices
/// ([`widgets::segmented_at`]).
fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    row: Rect,
    value: T,
    options: &[(T, &str)],
) -> Option<T> {
    let width: f32 = options.iter().map(|(_, text)| self::width(ui, text)).sum();
    let right = Pos2::new(choices_at(row) + width, row.center().y);
    widgets::segmented_at(ui, right, value, options)
}

/// The width of an option of [`widgets::segmented_at`] that says `text`.
fn width(ui: &Ui, text: &str) -> f32 {
    widgets::segment_width(ui, text)
}

/// An outlined button the height of an option, its left edge at `left`,
/// centred on its height; true when clicked.
pub(super) fn action(ui: &mut Ui, left: Pos2, id: Id, text: &str) -> bool {
    let size = eframe::egui::vec2(width(ui, text), widgets::SEGMENT_HEIGHT);
    let rect = Rect::from_min_size(Pos2::new(left.x, left.y - size.y / 2.0), size);
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    let fill = if response.hovered() {
        theme::CELL_HOVER
    } else {
        theme::BLACK
    };
    painter.rect_filled(rect, 0.0, fill);
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, theme::DIM), StrokeKind::Inside);
    align::text(
        painter,
        rect.center(),
        Align::Center,
        text,
        theme::label(12.5),
        theme::WHITE,
    );
    response.clicked()
}

/// `text` cut to `max` characters, with an ellipsis.
pub(super) fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let head: String = text.chars().take(max - 1).collect();
    format!("{head}…")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(id: &str, primary: bool) -> Monitor {
        Monitor {
            id: id.into(),
            number: 0,
            primary,
            model: None,
        }
    }

    #[test]
    fn a_device_mirrors_the_monitor_chosen_or_the_primary() {
        let monitors = [monitor("HDMI-1", false), monitor("eDP-1", true)];
        assert_eq!(shown_monitor(&monitors, Some("HDMI-1")), 0);
        assert_eq!(shown_monitor(&monitors, None), 1);
        // One that is gone gives way to the primary.
        assert_eq!(shown_monitor(&monitors, Some("DP-3")), 1);
        assert_eq!(shorten("DELL U2720Q", 20), "DELL U2720Q");
        assert_eq!(shorten("A monitor with a very long name", 10), "A monitor…");
    }

    #[test]
    fn the_sound_row_offers_the_button_only_where_it_can_play() {
        assert_eq!(sound_row((Some(Sound::Plays), true, true)), SoundRow::Plays);
        assert_eq!(sound_row((Some(Sound::Muted), true, true)), SoundRow::Offer);
        assert_eq!(sound_row((None, true, true)), SoundRow::Offer);
        assert_eq!(
            sound_row((None, true, false)),
            SoundRow::Said(Why::SwitchedOff)
        );
        assert_eq!(
            sound_row((Some(Sound::Plays), false, true)),
            SoundRow::Said(Why::NoSound)
        );
    }
}
