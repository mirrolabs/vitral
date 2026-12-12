// SPDX-License-Identifier: AGPL-3.0-only
//! The note that asks people who use Vitral a lot to support the project
//! ([`crate::support`] says when): a calm card in the devices' column,
//! shown only while no device shows the screen. A heart, a question and a
//! line, as a device's card lays out its picture and name; under them
//! "Support" with a cup, which opens the donation page, "Not now", and on
//! the right a small link that puts it away for good.

use eframe::egui::{
    Align, CursorIcon, Id, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::support::Answer;
use crate::texts::Texts;
use crate::theme;
use crate::ui::{align, blocks, device, icons, widgets};

/// The room between the heart and the words, as on a device's card, and
/// between the buttons.
const GAP: f32 = 12.0;
const BETWEEN: f32 = 8.0;
/// The middle of the question and the heart, from the card's top: the
/// heart's blocks 16 below it, as the buttons are 16 above its foot.
const HEAD: f32 = 24.0;
/// The room between the question's middle and the line under it, and
/// between that line and the buttons.
const UNDER: f32 = 12.0;
const ABOVE_BUTTONS: f32 = 16.0;
/// The room inside a button either side of its words, and between its
/// words and the cup.
const INSIDE: f32 = 16.0;
const CUP: f32 = 8.0;

/// Draws the note across the width there is; returns the answer clicked.
pub fn note(ui: &mut Ui, texts: &Texts) -> Option<Answer> {
    let width = ui.available_width();
    let pad = device::PAD;
    let left = pad + 24.0 + GAP;
    let room = (width - left - pad).max(80.0);
    let body = ui.painter().layout(
        texts.support_body.to_owned(),
        theme::text(14.0),
        theme::DIM,
        room,
    );
    let body_top = HEAD + UNDER;
    let row = (body_top + body.size().y + ABOVE_BUTTONS).round();
    let support_wide = button_width(ui, texts.support_yes, true);
    let later_wide = button_width(ui, texts.support_later, false);
    let never = ui.painter().layout_no_wrap(
        texts.support_never.to_owned(),
        theme::label(11.0),
        theme::DIM,
    );
    // The link at the right of the buttons' row, or under them where the
    // row is too narrow.
    let buttons = support_wide + BETWEEN + later_wide;
    let beside = left + buttons + 2.0 * GAP + never.size().x <= width - pad;
    let link_row = if beside {
        row
    } else {
        row + widgets::SEGMENT_HEIGHT + BETWEEN
    };
    let height = link_row + widgets::SEGMENT_HEIGHT + pad;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let top = rect.top();
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, theme::BLACK);
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, theme::RULE), StrokeKind::Inside);
    let head = (top + HEAD).round();
    blocks::centred(
        painter,
        &icons::HEART,
        Pos2::new(rect.left() + pad + 12.0, head),
        1.0,
        theme::DIM,
    );
    align::text(
        painter,
        Pos2::new(rect.left() + left, head),
        Align::Min,
        texts.support_question,
        theme::text(15.0),
        theme::WHITE,
    );
    painter.galley(
        Pos2::new(rect.left() + left, (top + body_top).round()),
        body,
        theme::DIM,
    );
    let id = ui.make_persistent_id("support note");
    let middle = (top + row + widgets::SEGMENT_HEIGHT / 2.0).round();
    let mut x = rect.left() + left;
    let mut answer = None;
    let support = button(ui, id.with("yes"), (x, middle), texts.support_yes, true);
    if support.clicked() {
        answer = Some(Answer::Support);
    }
    x += support_wide + BETWEEN;
    if button(
        ui,
        id.with("later"),
        (x, middle),
        texts.support_later,
        false,
    )
    .clicked()
    {
        answer = Some(Answer::NotNow);
    }
    let link_middle = (top + link_row + widgets::SEGMENT_HEIGHT / 2.0).round();
    let link_at = if beside {
        Pos2::new(rect.right() - pad, link_middle)
    } else {
        Pos2::new(rect.left() + left + never.size().x, link_middle)
    };
    if link(ui, id.with("never"), link_at, texts.support_never).clicked() {
        answer = Some(Answer::Never);
    }
    answer
}

/// The width of a button that says `text`, with the cup where `cup`.
fn button_width(ui: &Ui, text: &str, cup: bool) -> f32 {
    let words = ui
        .painter()
        .layout_no_wrap(text.to_owned(), theme::label(12.5), theme::DIM)
        .size()
        .x;
    let cup = if cup {
        CUP + blocks::ink_size(&icons::SMALL_CUP, 1.0).x
    } else {
        0.0
    };
    (INSIDE + words + cup + INSIDE).round()
}

/// An outlined button, its left edge and middle at `(left, middle)`: the
/// one that supports with white words, a lighter frame and the cup; the
/// other quieter.
fn button(ui: &mut Ui, id: Id, (left, middle): (f32, f32), text: &str, cup: bool) -> Response {
    let size = Vec2::new(button_width(ui, text, cup), widgets::SEGMENT_HEIGHT);
    let rect = Rect::from_min_size(Pos2::new(left, middle - size.y / 2.0), size);
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    let fill = if response.hovered() {
        theme::CELL_HOVER
    } else {
        theme::BLACK
    };
    let (frame, color) = match (cup, response.hovered()) {
        (true, _) => (theme::DIM, theme::WHITE),
        (false, true) => (theme::RULE, theme::WHITE),
        (false, false) => (theme::RULE, theme::DIM),
    };
    painter.rect_filled(rect, 0.0, fill);
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, frame), StrokeKind::Inside);
    let words = align::text(
        painter,
        Pos2::new(rect.left() + INSIDE, middle),
        Align::Min,
        text,
        theme::label(12.5),
        color,
    );
    if cup {
        // The cup's body level with the words; its steam rises above.
        let at = Pos2::new(words.right() + CUP, middle - icons::SMALL_CUP_BODY);
        blocks::from_left(painter, &icons::SMALL_CUP, at, 1.0, color);
    }
    response
}

/// The small link that puts the note away for good, its right edge and
/// middle at `right`.
fn link(ui: &mut Ui, id: Id, right: Pos2, text: &str) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), theme::label(11.0), theme::DIM);
    let area = Rect::from_min_max(
        Pos2::new(
            right.x - galley.size().x,
            right.y - widgets::SEGMENT_HEIGHT / 2.0,
        ),
        Pos2::new(right.x, right.y + widgets::SEGMENT_HEIGHT / 2.0),
    );
    let response = ui
        .interact(area, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let color = if response.hovered() {
        theme::WHITE
    } else {
        theme::DIM
    };
    let words = align::text(
        ui.painter(),
        right,
        Align::Max,
        text,
        theme::label(11.0),
        color,
    );
    // Underlined, a pixel under the words, to read as a link.
    let line = Rect::from_min_max(
        Pos2::new(words.left(), (right.y + 6.0).round()),
        Pos2::new(words.right(), (right.y + 7.0).round()),
    );
    ui.painter().rect_filled(line, 0.0, color);
    response
}
