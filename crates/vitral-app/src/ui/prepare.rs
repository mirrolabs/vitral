// SPDX-License-Identifier: AGPL-3.0-only
//! The screen before sharing: a headline, the settings as the rows of a
//! sheet, the illustration in a column of its own, and a bar at the bottom
//! of the window with the button that starts, which stays in sight however
//! many options are open: what is above it scrolls.

use eframe::egui::{
    self, Align2, CursorIcon, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, Ui, UiBuilder,
    Vec2,
};

use super::share::Action;
use crate::activation::Outcome;
use crate::share::{Mode, Sender, Share};
use crate::texts::Texts;
use crate::theme;
use crate::ui::{advanced, bar, blocks, figure, home, more, widgets};

/// Where Vitral's download for Windows is, which includes its display
/// driver (docs/windows.md, Extending the desktop).
const DOWNLOAD_URL: &str = "https://vitral.sh/#download";

/// The widest the sheet of settings gets.
const SHEET: f32 = 560.0;
/// The height of a setting's row, and where its choices start.
const ROW: f32 = 56.0;
const CHOICES_AT: f32 = 200.0;
/// The room above and below a note, between it and the rules.
const NOTE_PAD: f32 = 14.0;
/// Where a setting's name starts, after its number.
const NAME_AT: f32 = 32.0;

/// Draws the screen; returns what the user asked for, if anything.
pub fn show(ui: &mut Ui, texts: &Texts, share: &mut Share, time: f64) -> Option<Action> {
    let start = ui.cursor().top();
    home::header(ui, None);
    let split = bar::split(ui);
    let (left, column) = figure::split(ui, start, &split);
    let mut action = None;
    // The settings, scrolling above the bar where they do not fit.
    ui.scope_builder(UiBuilder::new().max_rect(left), |ui| {
        more::area(ui, "share settings", |ui| {
            action = settings(ui, texts, share);
        });
    });
    let (painter, rect, caption) = figure::frame(ui, column);
    figure::monitor(&painter, rect, time);
    figure::caption(&painter, caption, texts.share_devices);
    let button = bar::show(ui, &split, |ui| start_button(ui, texts.start_sharing));
    if share.awaiting_cards() {
        // Sharing starts once the graphics cards are known: a spinner in
        // place of the arrow until then.
        let at = button.rect.right_center() - Vec2::new(26.0, 0.0);
        let painter = ui.painter();
        painter.rect_filled(
            Rect::from_center_size(at, Vec2::splat(24.0)),
            0.0,
            theme::BLACK,
        );
        blocks::spinner(painter, at, 14.0, time);
    } else if button.clicked() {
        action = Some(Action::Start);
    }
    action
}

/// The settings: the way back, the headline and the sheet.
fn settings(ui: &mut Ui, texts: &Texts, share: &mut Share) -> Option<Action> {
    let mut action = None;
    if widgets::back(ui, texts.back).clicked() {
        action = Some(Action::Back);
    }
    ui.add_space(28.0);
    widgets::section_label(ui, texts.share_title);
    ui.add_space(12.0);
    let (first, second) = texts.share_headline;
    widgets::headline(ui, first, second, 44.0);
    ui.add_space(30.0);
    if crate::share::x11_session() {
        let (title, body) = texts.x11_session;
        widgets::notice(ui, title, body, "");
        ui.add_space(24.0);
    }
    // Windows extends where its virtual display driver is installed.
    let driver_known = share.driver_known();
    let can_extend = share.can_extend();
    let s = &mut share.settings;
    numbered(ui, Some(1), texts.how, |ui| {
        let modes = [(Mode::Extend, texts.extend), (Mode::Mirror, texts.mirror)];
        let offered = if can_extend || !driver_known {
            &modes[..]
        } else {
            &modes[1..]
        };
        if driver_known && !can_extend {
            s.mode = Mode::Mirror;
        }
        widgets::segmented(ui, &mut s.mode, offered);
    });
    if driver_known && !can_extend && Sender::HERE == Sender::Windows {
        action = activation_row(ui, texts, share).or(action);
    }
    let s = &mut share.settings;
    numbered(ui, Some(2), texts.smoothness, |ui| {
        widgets::segmented(ui, &mut s.refresh, &[(60, "60 Hz"), (120, "120 Hz")]);
    });
    // The rest, which most never need, folded ([`advanced`]).
    advanced::options(ui, texts, share);
    if let Some(error) = &share.error {
        ui.add_space(16.0);
        widgets::notice(ui, texts.missing, error, "");
    }
    ui.add_space(16.0);
    action
}

/// A setting without a number: a row of the sheet; one without a name
/// holds a note to the row above.
pub(super) fn row(ui: &mut Ui, name: &str, choices: impl FnOnce(&mut Ui)) {
    numbered(ui, None, name, choices);
}

/// A setting: a row of the sheet between two rules, its number and its
/// name in mono capitals on the left, level with its choices; rows one
/// under another share their rules.
pub(super) fn numbered(
    ui: &mut Ui,
    index: Option<usize>,
    name: &str,
    choices: impl FnOnce(&mut Ui),
) {
    let (left, top, width) = sheet(ui);
    let background = ui.painter().add(Shape::Noop);
    let note = name.is_empty();
    // A note sits at the middle of its row, as far from either rule.
    let pad = if note {
        NOTE_PAD
    } else {
        (ROW - widgets::SEGMENT_HEIGHT) / 2.0
    };
    let room = Rect::from_min_size(
        Pos2::new(left + CHOICES_AT, top + pad),
        Vec2::new(width - CHOICES_AT, 400.0),
    );
    let content = ui
        .scope_builder(UiBuilder::new().max_rect(room), |ui| {
            // A note wraps within its row, rather than run past the sheet.
            if note {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                ui.vertical(choices)
            } else {
                ui.horizontal(choices)
            }
        })
        .response
        .rect;
    let height = if note {
        content.height() + 2.0 * pad
    } else {
        (content.height() + 2.0 * pad).max(ROW)
    };
    let rect = Rect::from_min_size(Pos2::new(left, top), Vec2::new(width, height));
    ui.painter().set(background, sheet_row(rect));
    let middle = top + ROW / 2.0;
    if let Some(index) = index {
        ui.painter().text(
            Pos2::new(left, middle),
            Align2::LEFT_CENTER,
            format!("{index:02}"),
            theme::label(12.0),
            theme::FAINT,
        );
    }
    ui.painter().text(
        Pos2::new(left + NAME_AT, middle),
        Align2::LEFT_CENTER,
        crate::texts::caps(name),
        theme::label(12.0),
        theme::DIM,
    );
    end_row(ui, rect);
}

/// Where the next row of the sheet goes: its left, its top, its width.
pub(super) fn sheet(ui: &Ui) -> (f32, f32, f32) {
    let width = SHEET.min(ui.available_width());
    (ui.max_rect().left(), ui.cursor().top(), width)
}

/// A row's ground: black over the field of blocks, a rule above and below.
pub(super) fn sheet_row(rect: Rect) -> Shape {
    let stroke = Stroke::new(1.0, theme::RULE);
    Shape::Vec(vec![
        Shape::rect_filled(rect, 0.0, theme::BLACK),
        Shape::hline(rect.x_range(), rect.top(), stroke),
        Shape::hline(rect.x_range(), rect.bottom(), stroke),
    ])
}

/// Moves on past the row `rect`: the next row's top rule lies on its
/// bottom one.
pub(super) fn end_row(ui: &mut Ui, rect: Rect) {
    ui.advance_cursor_after_rect(rect);
    ui.add_space(-ui.spacing().item_spacing.y);
}

/// The white button that starts: its words on the left, an arrow on the
/// right that steps forward under the pointer.
pub(super) fn start_button(ui: &mut Ui, text: &str) -> Response {
    let font = theme::headline(16.0);
    let words = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, theme::BLACK);
    let width = (words.size().x + 96.0).max(260.0);
    let size = Vec2::new(width, widgets::BUTTON_HEIGHT + 4.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.12);
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, theme::WHITE);
    let at = Pos2::new(rect.left() + 20.0, rect.center().y - words.size().y / 2.0);
    painter.galley(at, words, theme::BLACK);
    painter.text(
        rect.right_center() - Vec2::new(20.0 - 4.0 * hover, 0.0),
        Align2::RIGHT_CENTER,
        "→",
        theme::headline(18.0),
        theme::BLACK,
    );
    response
}

/// Where Windows cannot extend yet: the button that activates the extra
/// screens with the driver that comes with Vitral, and what it is doing;
/// or, for a copy without it (built from source), where to download the
/// copy that includes it.
fn activation_row(ui: &mut Ui, texts: &Texts, share: &mut Share) -> Option<Action> {
    let faint = |text: &str| {
        RichText::new(text)
            .font(theme::label(11.0))
            .color(theme::FAINT)
    };
    let mut action = None;
    if !share.bundled_driver {
        row(ui, "", |ui| {
            ui.label(faint(texts.extend_needs_driver));
            let link = ui.link(faint(texts.extend_get_driver).color(theme::DIM));
            if link.clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(DOWNLOAD_URL));
            }
        });
        return None;
    }
    let activating = share.activating();
    let activated = share.activated;
    row(ui, "", |ui| {
        ui.vertical(|ui| {
            if activating {
                ui.label(faint(texts.extend_activating).color(theme::DIM));
                return;
            }
            if widgets::secondary(ui, texts.extend_activate).clicked() {
                action = Some(Action::Activate);
            }
            let said = match activated {
                Some(Outcome::Restart) => texts.extend_restart,
                Some(Outcome::Failed) => texts.extend_failed,
                _ => texts.extend_activate_note,
            };
            ui.label(faint(said));
        });
    });
    action
}
