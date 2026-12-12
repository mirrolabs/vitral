// SPDX-License-Identifier: AGPL-3.0-only
//! The advanced options of sharing, folded under one line: where the screen
//! goes (browsers or one computer), how video is coded, which graphics card
//! codes it, and where browsers get the receiver page. Most never need
//! them, and they are chosen well by default; they stay one click away for
//! a computer where the default does not suit. They show open while one
//! is not at its default, so that nothing chosen is hidden. On Windows the
//! last of them removes Vitral from the computer ([`super::remove`]).

use eframe::egui::{
    self, Align2, Id, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, Ui, Vec2,
};

use super::prepare::{end_row, row, sheet, sheet_row};
use crate::share::{Page, Settings, Share, Target, Video};
use crate::texts::Texts;
use crate::theme;
use crate::ui::widgets;

/// The advanced options, under the line that opens and closes them.
pub fn options(ui: &mut Ui, texts: &Texts, share: &mut Share) {
    let id = ui.make_persistent_id("advanced options");
    // For pictures of the window: `VITRAL_APP_ADVANCED` opens them.
    let changed = !at_defaults(&share.settings, share.gpu)
        || std::env::var_os("VITRAL_APP_ADVANCED").is_some();
    let open = ui.data_mut(|d| *d.get_persisted_mut_or(id, changed));
    let summary = [texts.target, texts.video, texts.page].join(" · ");
    let opened = id.with("opened");
    if fold(ui, id.with("line"), texts.advanced, &summary, open).clicked() {
        ui.data_mut(|d| d.insert_persisted(id, !open));
        ui.data_mut(|d| d.insert_temp(opened, !open));
    }
    if open {
        let top = ui.cursor().top();
        rows(ui, texts, share);
        // Just opened: the options come into sight, as they lie below
        // the window's bottom on a small window.
        if ui
            .data_mut(|d| d.remove_temp::<bool>(opened))
            .unwrap_or(false)
        {
            let shown = Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=ui.cursor().top());
            ui.scroll_to_rect(shown, Some(egui::Align::Max));
        }
    }
}

/// The row that opens and closes the options, the third of the sheet: a
/// small triangle, right while folded and down while open, the line's
/// words, and on the right what the options are about.
fn fold(ui: &mut Ui, id: Id, words: &str, summary: &str, open: bool) -> Response {
    let (left, top, width) = sheet(ui);
    let rect = Rect::from_min_size(Pos2::new(left, top), Vec2::new(width, 48.0));
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let color = if response.hovered() {
        theme::WHITE
    } else {
        theme::DIM
    };
    let painter = ui.painter();
    painter.add(sheet_row(rect));
    let middle = rect.center().y;
    painter.text(
        Pos2::new(left, middle),
        Align2::LEFT_CENTER,
        "03",
        theme::label(12.0),
        theme::FAINT,
    );
    let c = Pos2::new(left + 37.0, middle);
    let points = if open {
        vec![
            c + Vec2::new(-4.0, -2.0),
            c + Vec2::new(4.0, -2.0),
            c + Vec2::new(0.0, 3.0),
        ]
    } else {
        vec![
            c + Vec2::new(-2.0, -4.0),
            c + Vec2::new(3.0, 0.0),
            c + Vec2::new(-2.0, 4.0),
        ]
    };
    painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
    painter.text(
        Pos2::new(left + 50.0, middle),
        Align2::LEFT_CENTER,
        crate::texts::caps(words),
        theme::label(12.0),
        color,
    );
    if !open {
        painter.text(
            Pos2::new(rect.right(), middle),
            Align2::RIGHT_CENTER,
            crate::texts::caps(summary),
            theme::label(11.0),
            theme::FAINT,
        );
    }
    end_row(ui, rect);
    response
}

/// True while every advanced option is at its default, `gpu` included.
fn at_defaults(settings: &Settings, gpu: usize) -> bool {
    let default = Settings::default();
    settings.target == default.target
        && settings.video == default.video
        && settings.page == default.page
        && gpu == 0
}

/// The advanced options themselves.
fn rows(ui: &mut Ui, texts: &Texts, share: &mut Share) {
    let gpus = share.gpus().to_vec();
    let s = &mut share.settings;
    let before = s.target;
    row(ui, texts.target, |ui| {
        let options = [
            (Target::Browsers, texts.target_browsers),
            (Target::Computer, texts.target_computer),
        ];
        widgets::segmented(ui, &mut s.target, &options);
    });
    if s.target == Target::Computer {
        // Just chosen: the field for the computer's address comes into
        // sight, and takes the keyboard.
        let chosen = before != Target::Computer;
        row(ui, texts.computer_address, |ui| {
            let edit = egui::TextEdit::singleline(&mut share.computer)
                .font(theme::label(14.0))
                .hint_text("192.168.1.13")
                .desired_width(260.0);
            let field = ui.add(edit);
            if chosen {
                field.request_focus();
                field.scroll_to_me(Some(egui::Align::Center));
            }
        });
    }
    let s = &mut share.settings;
    row(ui, texts.video, |ui| {
        let options = [
            (Video::Gpu, texts.video_gpu),
            (Video::Cpu, texts.video_cpu),
            (Video::Off, texts.video_off),
        ];
        widgets::segmented(ui, &mut s.video, &options);
    });
    // On a computer with more than one graphics card, which one encodes.
    if gpus.len() > 1 && s.video != Video::Off {
        row(ui, texts.gpu, |ui| {
            let mut options = vec![(0, texts.gpu_auto)];
            options.extend(
                gpus.iter()
                    .enumerate()
                    .map(|(i, g)| (i + 1, g.label.as_str())),
            );
            widgets::segmented(ui, &mut share.gpu, &options);
        });
        if cfg!(windows) {
            let note = if share.gpu == 0 {
                texts.gpu_auto_note
            } else {
                texts.gpu_card_note
            };
            row(ui, "", |ui| note_label(ui, note));
        }
    }
    let s = &mut share.settings;
    if s.target == Target::Browsers {
        row(ui, texts.page, |ui| {
            widgets::segmented(
                ui,
                &mut s.page,
                &[
                    (Page::Website, texts.page_web),
                    (Page::Local, texts.page_local),
                ],
            );
        });
        // Only the page comes from the website, never the screen.
        if s.page == Page::Website {
            row(ui, "", |ui| note_label(ui, texts.page_web_note));
        }
    }
    // Last: removing Vitral from this computer, where it installed something.
    super::remove::options(ui, texts, share);
}

/// A short note under a choice, faint.
fn note_label(ui: &mut Ui, note: &str) {
    ui.label(
        RichText::new(note)
            .font(theme::label(11.0))
            .color(theme::FAINT),
    );
}
