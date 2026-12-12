// SPDX-License-Identifier: AGPL-3.0-only
//! The first screen: the two things the application does.

use eframe::egui::{self, Align, Align2, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use crate::support::DONATE_URL;
use crate::texts::{Language, Texts};
use crate::theme;
use crate::ui::cells::{self, Cell};
use crate::ui::{align, bar, blocks, icons, languages, widgets};

/// What the user chose.
pub enum Choice {
    Share,
    Receive,
    Language(Language),
    /// The guide of the first time, again.
    Guide,
    /// Write a problem report ([`crate::report`]).
    Report,
}

/// The bar at the top of every screen: the logo and the name, and on the
/// right `status` (a live dot when `live`). Returns the bar, for what
/// else goes on its right.
pub fn header(ui: &mut Ui, status: Option<(&str, bool)>) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::hover());
    let painter = ui.painter();
    blocks::logo(painter, rect.left_center() - Vec2::new(0.0, 11.0), 22.0);
    align::text(
        painter,
        rect.left_center() + Vec2::new(32.0, 0.0),
        Align::Min,
        "VITRAL",
        theme::label(14.0),
        theme::WHITE,
    );
    if let Some((text, live)) = status {
        self::status(ui, rect.right_center(), text, live);
    }
    let y = rect.bottom() + 8.0;
    ui.painter()
        .hline(rect.x_range(), y, Stroke::new(1.0, theme::RULE));
    ui.add_space(24.0);
    rect
}

/// A status, its right edge at `right`: a square dot, green when `live`,
/// and `text` in mono capitals. Returns its left edge.
pub fn status(ui: &Ui, right: Pos2, text: &str, live: bool) -> f32 {
    let painter = ui.painter();
    let words = align::text(
        painter,
        right,
        Align::Max,
        &crate::texts::caps(text),
        theme::label(12.0),
        theme::DIM,
    );
    let color = if live {
        // Steady: a pulsing block reads as flicker.
        theme::OK
    } else {
        theme::FAINT
    };
    let dot = crate::ui::news::dot(Pos2::new(words.left() - 14.0, right.y));
    painter.rect_filled(dot, 0.0, color);
    dot.left()
}

/// The room between the choices and the bar's rule.
const ABOVE_BAR: f32 = 28.0;

/// Draws the first screen; returns the choice made, if any.
pub fn show(
    ui: &mut Ui,
    texts: &Texts,
    language: Language,
    can_share: bool,
    can_extend: bool,
) -> Option<Choice> {
    header(ui, None);
    donate(ui, texts.donate);
    let split = bar::split(ui);
    ui.add_space(28.0);
    widgets::headline(ui, texts.tagline.0, texts.tagline.1, 44.0);
    ui.add_space(36.0);
    let room = split.above.bottom() - ABOVE_BAR - ui.cursor().top();
    let share_body = if can_share && can_extend {
        texts.share_body
    } else if can_share {
        texts.share_body_mirror
    } else {
        texts.share_soon
    };
    let choices = [
        Cell {
            icon: &icons::SHARE,
            title: texts.share_title,
            body: share_body,
        },
        Cell {
            icon: &icons::RECEIVE,
            title: texts.receive_title,
            body: texts.receive_body,
        },
    ];
    let mut choice = match cells::row(ui, &choices, room.clamp(200.0, 300.0)) {
        Some(0) if can_share => Some(Choice::Share),
        Some(1) => Some(Choice::Receive),
        _ => None,
    };
    // The bar: the name, the way to the guide and the way to report a
    // problem on the left, the language on the right.
    bar::show(ui, &split, |ui| {
        if let Some(chosen) = languages::picker(ui, language) {
            choice = Some(Choice::Language(chosen));
        }
        if let Some(chosen) = footer(ui, texts) {
            choice = Some(chosen);
        }
    });
    choice
}

/// The invitation to support the project, a cup and a few words at the top
/// right, in the header's place for a status; it opens the donation page in
/// the browser.
fn donate(ui: &mut Ui, text: &str) {
    let top = ui.max_rect();
    let galley =
        ui.painter()
            .layout_no_wrap(crate::texts::caps(text), theme::label(12.0), theme::DIM);
    let size = Vec2::new(galley.size().x + 38.0, 32.0);
    let area = Rect::from_min_size(Pos2::new(top.right() - size.x, top.top() + 4.0), size);
    let response = ui
        .interact(area, ui.scope_id().with("donate"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let color = if response.hovered() {
        theme::WHITE
    } else {
        theme::DIM
    };
    // The cup's body, rows 9 to 21 of its 24, is centered on the text; the
    // steam rises above. A block is one pixel, for sharp edges.
    let side = 24.0;
    let unit = side / 24.0;
    let cup = Rect::from_min_size(
        Pos2::new(area.left() + 2.0, (area.center().y - 15.0 * unit).round()),
        Vec2::splat(side),
    );
    blocks::icon(ui.painter(), &icons::CUP, cup, color);
    ui.painter().galley(
        Pos2::new(cup.right() + 10.0, area.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    if response.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(DONATE_URL));
    }
}

/// The name and version at the left of the bar, and after them the way
/// back to the guide and the way to report a problem; the one clicked.
fn footer(ui: &mut Ui, texts: &Texts) -> Option<Choice> {
    let rect = ui.max_rect();
    let middle = rect.center().y;
    let name = ui.painter().text(
        Pos2::new(rect.left(), middle),
        Align2::LEFT_CENTER,
        format!(
            "MIRROLABS · VITRAL {} · AGPL-3.0",
            env!("CARGO_PKG_VERSION")
        ),
        theme::label(10.5),
        theme::FAINT,
    );
    let (guide, right) = link(ui, name.right() + 24.0, texts.guide.again, "guide");
    let (report, _) = link(ui, right + 24.0, texts.report, "report");
    match (guide, report) {
        (true, _) => Some(Choice::Guide),
        (_, true) => Some(Choice::Report),
        _ => None,
    }
}

/// A link of the bar, `text` in mono capitals from `left`, lighter under the
/// pointer. Returns whether it was clicked, and its right edge.
fn link(ui: &mut Ui, left: f32, text: &str, id: &str) -> (bool, f32) {
    let middle = ui.max_rect().center().y;
    let galley =
        ui.painter()
            .layout_no_wrap(crate::texts::caps(text), theme::label(10.5), theme::DIM);
    let at = Pos2::new(left, middle - galley.size().y / 2.0);
    let area = Rect::from_min_size(at, galley.size()).expand(4.0);
    let response = ui
        .interact(area, ui.scope_id().with(id), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let color = if response.hovered() {
        theme::WHITE
    } else {
        theme::DIM
    };
    let right = at.x + galley.size().x;
    ui.painter().galley(at, galley, color);
    (response.clicked(), right)
}
