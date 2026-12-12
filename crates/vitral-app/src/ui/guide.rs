// SPDX-License-Identifier: AGPL-3.0-only
//! The guide shown the first time, and again from the first screen: the
//! three steps from this computer to a screen on another device, each in a
//! cell with its picture in blocks. The pictures light up in turn, in the
//! order of the steps.

use eframe::egui::{Align2, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::texts::Texts;
use crate::theme;
use crate::ui::blocks::{self, Icon};
use crate::ui::{home, icons, widgets};

/// How long each step's picture stays lit, in seconds.
const TURN: f64 = 1.4;
/// The room around a cell's content.
const PAD: f32 = 28.0;

/// The steps' pictures, in their order.
const PICTURES: [&Icon; 3] = [&icons::SHARE, &icons::QR, &icons::CHECK];

/// Draws the guide; true when the user is done with it.
pub fn show(ui: &mut Ui, texts: &Texts, time: f64) -> bool {
    let guide = &texts.guide;
    home::header(ui, None);
    ui.add_space(4.0);
    widgets::section_label(ui, guide.label);
    ui.add_space(14.0);
    widgets::headline(ui, guide.headline.0, guide.headline.1, 40.0);
    ui.add_space(30.0);
    let width = ui.available_width() / 3.0;
    let height = 250.0_f32.max(ui.available_height() - 110.0).min(290.0);
    let lit = ((time / TURN) as usize) % PICTURES.len();
    // The titles line up: the room under them is the longest text's.
    let room = guide
        .steps
        .iter()
        .map(|(_, body)| {
            let galley = ui.painter().layout(
                (*body).to_owned(),
                theme::text(14.0),
                theme::DIM,
                width - PAD * 2.0,
            );
            galley.size().y
        })
        .fold(0.0, f32::max);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (index, ((title, body), picture)) in guide.steps.iter().zip(PICTURES).enumerate() {
            let step = Step {
                index,
                picture,
                title,
                body,
                room,
                lit: index == lit,
            };
            step.paint(ui, Vec2::new(width, height));
        }
    });
    ui.add_space(28.0);
    widgets::primary(ui, &format!("{}  →", guide.start)).clicked()
}

/// One step: its number, its picture, its title and what to do, and the
/// room kept for that text.
struct Step<'a> {
    index: usize,
    picture: &'a Icon,
    title: &'a str,
    body: &'a str,
    room: f32,
    lit: bool,
}

impl Step<'_> {
    fn paint(&self, ui: &mut Ui, size: Vec2) {
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::CELL);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, theme::RULE), StrokeKind::Inside);
        let color = if self.lit { blocks::BLUE } else { theme::WHITE };
        blocks::icon(
            &painter,
            self.picture,
            Rect::from_min_size(rect.min + Vec2::splat(PAD), Vec2::splat(48.0)),
            color,
        );
        painter.text(
            Pos2::new(rect.right() - PAD, rect.top() + PAD),
            Align2::RIGHT_TOP,
            format!("{:02}", self.index + 1),
            theme::label(12.0),
            if self.lit { theme::WHITE } else { theme::FAINT },
        );
        let body = painter.layout(
            self.body.to_owned(),
            theme::text(14.0),
            theme::DIM,
            rect.width() - PAD * 2.0,
        );
        let body_top = rect.bottom() - PAD - self.room;
        painter.text(
            Pos2::new(rect.left() + PAD, body_top - 10.0),
            Align2::LEFT_BOTTOM,
            self.title,
            theme::headline(24.0),
            theme::WHITE,
        );
        painter.galley(Pos2::new(rect.left() + PAD, body_top), body, theme::DIM);
    }
}
