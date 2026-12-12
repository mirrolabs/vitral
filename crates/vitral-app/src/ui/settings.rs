// SPDX-License-Identifier: AGPL-3.0-only
//! A device's settings, under its card once opened: what it shows, a new
//! screen or the same as the computer's; where the sound plays; and the
//! size of what its own screen shows. The rest is folded under "More
//! options": which monitor it mirrors where the computer has several, how
//! many pictures a second its own monitor runs at, the size of the cursor
//! it shows, whether it may play the sound at all, and
//! forgetting it. The scale is applied once its slider is let go, as a
//! monitor rescaled redraws the whole desktop; the cursor as it moves.

use eframe::egui::{Align, CursorIcon, Id, Pos2, Rect, Sense, Ui, Vec2};

use super::choices::{self, SoundChosen, ROW};
use super::device::PAD;
use super::slider::{slider, toggle};
use crate::monitors::Monitor;
use crate::share::Sound;
use crate::texts::Texts;
use crate::theme;
use crate::ui::{align, blocks, icons};

/// The scales offered, in percent, as stops on the slider.
const SCALES: [u32; 7] = [100, 125, 150, 175, 200, 225, 250];
/// The cursor's sizes offered, in percent, and the step between them.
const CURSOR: (u32, u32, u32) = (50, 300, 10);
/// The room above the first row and below the last.
const EDGE: f32 = 8.0;
/// The width of the Auto option at a row's right end; where, from that
/// end, a slider's value ends (right-aligned, so that values line up
/// between rows) and its track ends.
const AUTO: f32 = 56.0;
const VALUE: f32 = AUTO + 16.0;
const TRACK_END: f32 = VALUE + 40.0 + 16.0;
/// Half the slider's thumb: at its least, the thumb's left edge lies on
/// the column of choices.
const THUMB: f32 = 6.0;

/// What the user did in a device's settings now.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Chosen {
    /// Whether it mirrors, and which monitor (`None` for the sender's
    /// choice).
    pub shows: Option<(bool, Option<String>)>,
    /// A scale (`None` for the one of its kind of device), once let go.
    pub scale: Option<Option<u32>>,
    /// A size of the cursor, as it changes.
    pub cursor: Option<u32>,
    /// Smooth (120 Hz) or not, for its own monitor.
    pub smooth: Option<bool>,
    /// "Play sound here", and the sound switched on or off.
    pub sound: SoundChosen,
    /// "More options" clicked, to fold or unfold them.
    pub more: bool,
    /// Turn the device's virtual screen off/remove (`false`) or back on (`true`).
    pub power: Option<bool>,
    /// The device is to be forgotten.
    pub forget: bool,
}

/// What a device's settings show of it.
pub(super) struct Of<'a> {
    pub id: &'a str,
    /// Whether the device is currently connected or paused by the user.
    pub connected: bool,
    pub disabled: bool,
    /// Whether the sender extends the desktop: the device then chooses
    /// between a monitor of its own and one that exists.
    pub extends: bool,
    /// Whether it mirrors, and which monitor, among `monitors`.
    pub mirror: bool,
    pub monitor: Option<&'a str>,
    pub monitors: &'a [Monitor],
    /// Its monitor's scale as chosen (`None` for its kind of device, which
    /// gives `auto`), and the size of the cursor it shows, in percent.
    pub scale: Option<u32>,
    pub auto: u32,
    pub cursor: u32,
    /// Whether its own monitor runs smooth.
    pub smooth: bool,
    /// The sound there, whether its link takes it, and whether it may play
    /// it.
    pub sound: (Option<Sound>, bool, bool),
}

/// The rows a device's settings show, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Row {
    Screen,
    Sound,
    Size,
    /// Turn off / remove / turn back on this device's screen.
    Power,
    /// The line that folds and unfolds the rest.
    More,
    Monitor,
    Refresh,
    Cursor,
    SoundSwitch,
    Forget,
}

/// The rows of `of`'s settings, with "More options" unfolded or not.
pub(super) fn rows(of: &Of<'_>, more: bool) -> Vec<Row> {
    // A device mirrors where the sender does not extend.
    let mirrors = of.mirror || !of.extends;
    let mut rows = Vec::new();
    if of.extends {
        rows.push(Row::Screen);
    }
    rows.push(Row::Sound);
    if !mirrors {
        rows.push(Row::Size);
    }
    rows.push(Row::Power);
    rows.push(Row::More);
    if more {
        if mirrors && of.monitors.len() > 1 {
            rows.push(Row::Monitor);
        }
        if !mirrors {
            rows.push(Row::Refresh);
        }
        rows.extend([Row::Cursor, Row::SoundSwitch, Row::Forget]);
    }
    rows
}

/// A device's settings, as `of` says, across the width there is, under
/// its card's head; "More options" unfolded if `more`.
pub(super) fn panel(ui: &mut Ui, texts: &Texts, of: &Of<'_>, more: bool) -> Chosen {
    let mut chosen = Chosen::default();
    let rows = rows(of, more);
    let height = 2.0 * EDGE + ROW * rows.len() as f32;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let inner = rect.shrink2(Vec2::new(PAD, EDGE));
    let key = ui.make_persistent_id(("device settings", of.id));
    // Each row is drawn where it lies: nothing in it takes room of the
    // layout, which the panel took whole.
    for (index, row) in rows.into_iter().enumerate() {
        let at = Rect::from_min_size(
            Pos2::new(inner.left(), inner.top() + ROW * index as f32),
            Vec2::new(inner.width(), ROW),
        );
        draw(ui, texts, of, (row, at, key, more), &mut chosen);
    }
    chosen
}

/// Draws `row` at `at`, and takes in what is done on it.
fn draw(
    ui: &mut Ui,
    texts: &Texts,
    of: &Of<'_>,
    (row, at, key, more): (Row, Rect, Id, bool),
    chosen: &mut Chosen,
) {
    match row {
        Row::Screen => {
            if let Some(mirror) = choices::screen(ui, texts, at, of.mirror) {
                chosen.shows = Some((mirror, of.monitor.map(str::to_owned).filter(|_| mirror)));
            }
        }
        Row::Sound => {
            chosen.sound.play_here = choices::sound_here(ui, texts, at, key, of.sound);
        }
        Row::Size => chosen.scale = scale(ui, texts, at, of),
        Row::Power => {
            let left = Pos2::new(choices::choices_at(at), at.center().y);
            let label = if of.disabled {
                texts.screen_on
            } else if of.connected {
                texts.screen_off
            } else {
                texts.screen_remove
            };
            if choices::action(ui, left, key.with("power"), label) {
                chosen.power = Some(of.disabled);
            }
        }
        Row::More => chosen.more = fold(ui, texts, at, key.with("more"), more),
        Row::Monitor => {
            if let Some(monitor) = choices::monitor(ui, texts, at, of.monitors, of.monitor) {
                chosen.shows = Some((true, Some(monitor)));
            }
        }
        Row::Refresh => chosen.smooth = choices::refresh(ui, texts, at, of.smooth),
        Row::Cursor => chosen.cursor = cursor(ui, texts, at, of),
        Row::SoundSwitch => {
            let (_, _, on) = of.sound;
            chosen.sound.on = choices::sound_switch(ui, texts, at, on);
        }
        Row::Forget => {
            let left = Pos2::new(choices::choices_at(at), at.center().y);
            chosen.forget = super::device::forget(ui, texts, of.id, left);
        }
    }
}

/// The line that folds and unfolds "More options", with a rule above it:
/// the triangle and its words, white under the pointer. True when clicked.
fn fold(ui: &mut Ui, texts: &Texts, row: Rect, id: Id, open: bool) -> bool {
    let response = ui
        .interact(row, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    // The rule on the row's top edge, across the rows' width.
    let rule = Rect::from_min_max(row.min, Pos2::new(row.right(), row.top() + 1.0));
    painter.rect_filled(rule, 0.0, theme::RULE);
    let middle = row.center().y.round();
    let color = if response.hovered() {
        theme::WHITE
    } else {
        theme::DIM
    };
    let mark = if open {
        &icons::UNFOLDED
    } else {
        &icons::FOLDED
    };
    // The triangle's blocks from the rows' left edge, in a slot as wide as
    // the widest of its two, so that the words never move.
    let at = Pos2::new(row.left(), middle);
    blocks::from_left(painter, mark, at, 1.0, color);
    let slot = blocks::ink_size(&icons::UNFOLDED, 1.0).x;
    align::text(
        painter,
        Pos2::new(row.left() + (slot + 8.0).round(), middle),
        Align::Min,
        &crate::texts::caps(texts.more_options),
        theme::label(11.0),
        color,
    );
    response.clicked()
}

/// A slider's track on `row`, from the column of choices to its value.
fn track(row: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(choices::choices_at(row) + THUMB, row.center().y - 8.0),
        Pos2::new(row.right() - TRACK_END, row.center().y + 8.0),
    )
}

/// A slider's value, after its track.
fn value(ui: &Ui, row: Rect, text: &str) {
    align::text(
        ui.painter(),
        Pos2::new(row.right() - VALUE, row.center().y),
        Align::Max,
        text,
        theme::label(13.0),
        theme::WHITE,
    );
}

/// The size of what the device's own monitor shows, its scale: stops from
/// 100 to 250 %, and Auto for its kind of device. The scale chosen, once
/// let go.
fn scale(ui: &mut Ui, texts: &Texts, row: Rect, of: &Of<'_>) -> Option<Option<u32>> {
    choices::caption(ui, row, texts.size);
    let (id, scale, auto) = (of.id, of.scale, of.auto);
    let mut chosen = None;
    let key = ui.make_persistent_id(("scale slider", id));
    let shown = scale.unwrap_or(auto);
    let auto_rect = Rect::from_min_max(
        Pos2::new(row.right() - AUTO, row.center().y - 12.0),
        Pos2::new(row.right(), row.center().y + 12.0),
    );
    let auto_on = scale.is_none();
    if toggle(ui, auto_rect, key.with("auto"), texts.scale_auto, auto_on) && !auto_on {
        chosen = Some(None);
    }
    let stops: Vec<f32> = SCALES.iter().map(|&s| s as f32).collect();
    let (picked, released) = slider(ui, track(row), key, shown as f32, &stops, None);
    let picked = picked.round() as u32;
    value(ui, row, &format!("{picked} %"));
    if released && (Some(picked) != scale) {
        chosen = Some(Some(picked));
    }
    chosen
}

/// The cursor's size: 50 to 300 %, applied as it moves.
fn cursor(ui: &mut Ui, texts: &Texts, row: Rect, of: &Of<'_>) -> Option<u32> {
    choices::caption(ui, row, texts.cursor_size);
    let key = ui.make_persistent_id(("cursor slider", of.id));
    let (min, max, step) = CURSOR;
    let range = [min as f32, max as f32];
    let (picked, _) = slider(
        ui,
        track(row),
        key,
        of.cursor as f32,
        &range,
        Some(step as f32),
    );
    let picked = picked.round() as u32;
    value(ui, row, &format!("{picked} %"));
    (picked != of.cursor).then_some(picked)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(extends: bool, mirror: bool, monitors: &[Monitor]) -> Of<'_> {
        Of {
            id: "a1",
            connected: true,
            disabled: false,
            extends,
            mirror,
            monitor: None,
            monitors,
            scale: None,
            auto: 100,
            cursor: 100,
            smooth: false,
            sound: (None, true, true),
        }
    }

    fn monitor(id: &str) -> Monitor {
        Monitor {
            id: id.into(),
            number: 0,
            primary: false,
            model: None,
        }
    }

    #[test]
    fn the_offered_scales_and_sizes_are_in_order() {
        assert!(SCALES.windows(2).all(|w| w[0] < w[1]));
        let (min, max, step) = CURSOR;
        assert!(min < 100 && 100 < max && (max - min) % step == 0);
    }

    #[test]
    fn three_settings_show_and_the_rest_is_folded() {
        let none = [];
        let own = of(true, false, &none);
        assert_eq!(
            rows(&own, false),
            [Row::Screen, Row::Sound, Row::Size, Row::Power, Row::More]
        );
        assert_eq!(
            rows(&own, true),
            [
                Row::Screen,
                Row::Sound,
                Row::Size,
                Row::Power,
                Row::More,
                Row::Refresh,
                Row::Cursor,
                Row::SoundSwitch,
                Row::Forget
            ]
        );
    }

    #[test]
    fn a_mirroring_device_has_no_size_and_may_choose_its_monitor() {
        let two = [monitor("eDP-1"), monitor("HDMI-1")];
        let same = of(true, true, &two);
        assert_eq!(
            rows(&same, false),
            [Row::Screen, Row::Sound, Row::Power, Row::More]
        );
        assert_eq!(rows(&same, true)[4], Row::Monitor);
        assert!(!rows(&same, true).contains(&Row::Refresh));
        // Where the sender only mirrors, there is no choice of screen.
        let one = [monitor("eDP-1")];
        let only = of(false, false, &one);
        assert_eq!(rows(&only, false), [Row::Sound, Row::Power, Row::More]);
        assert!(!rows(&only, true).contains(&Row::Monitor));
    }
}
