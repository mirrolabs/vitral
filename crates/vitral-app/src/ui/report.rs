// SPDX-License-Identifier: AGPL-3.0-only
//! What the window says once a problem report is written
//! ([`crate::report`]): in a cell at the foot of the window, over every
//! screen, a green dot and that it was saved, to be sent, the steps that
//! send it and the file's name, until a click on it or anywhere else, or
//! Escape, closes it; or, in the warning's colour, for a few seconds, that
//! it could not be.

use eframe::egui::{self, Align2, Pos2, Rect, Sense, Stroke, Vec2};

use crate::texts::Texts;
use crate::theme;

/// How long a failure shows, and how long it takes to fade, in seconds.
const SHOWN_FOR: f64 = 10.0;
const FADE: f64 = 0.5;

/// How long after it appears a click elsewhere is still taken as the
/// click that asked for the report, not one that closes it, in seconds.
const SETTLE: f64 = 0.3;

/// What a report came to: the name of its file, or none where it could
/// not be written; and when.
pub struct Written {
    pub file: Option<String>,
    pub at: f64,
    /// Closed by a click or Escape: what was saved stays until then.
    pub closed: bool,
}

/// Whether a press at `press`, or Escape, closes a notice drawn in `card`
/// that appeared at `at`, at `time`. A press on the card closes it through
/// its own click; one elsewhere closes it once it has settled.
fn dismissed(card: Rect, press: Option<Pos2>, escape: bool, at: f64, time: f64) -> bool {
    if escape {
        return true;
    }
    let settled = time - at >= SETTLE;
    settled && press.is_some_and(|pos| !card.contains(pos))
}

impl Written {
    /// How opaque it is at `time`; none once it is gone.
    pub fn opacity(&self, time: f64) -> Option<f32> {
        if self.closed {
            return None;
        }
        if self.file.is_some() {
            return Some(1.0);
        }
        let left = SHOWN_FOR - (time - self.at);
        let opacity = (left / FADE).clamp(0.0, 1.0) as f32;
        (opacity > 0.0).then_some(opacity)
    }
}

/// Draws what `written` came to, at `time`; true while it still shows. A
/// click on it or elsewhere, or Escape, closes it.
pub fn notice(ctx: &egui::Context, texts: &Texts, written: &mut Written, time: f64) -> bool {
    let Some(opacity) = written.opacity(time) else {
        return false;
    };
    let (dot, words) = match written.file {
        Some(_) => (theme::OK, texts.report_saved),
        None => (theme::WARN, texts.report_failed),
    };
    let frame = egui::Frame::NONE
        .fill(theme::CELL)
        .stroke(Stroke::new(1.0, theme::RULE))
        .inner_margin(egui::Margin::same(14));
    let shown = egui::Area::new(egui::Id::unique("vitral report written"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -72.0))
        .sense(Sense::click())
        .show(ctx, |ui| {
            ui.multiply_opacity(opacity);
            frame.show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                    let square = egui::Rect::from_center_size(rect.center(), Vec2::splat(8.0));
                    ui.painter().rect_filled(square, 0.0, dot);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(
                            egui::RichText::new(words)
                                .font(theme::text(14.0))
                                .color(theme::WHITE),
                        );
                        if let Some(file) = &written.file {
                            ui.label(
                                egui::RichText::new(texts.report_steps)
                                    .font(theme::text(13.0))
                                    .color(theme::WHITE),
                            );
                            ui.label(
                                egui::RichText::new(file)
                                    .font(theme::label(11.0))
                                    .color(theme::DIM),
                            );
                        }
                    });
                });
            });
        });
    let (press, escape) = ctx.input(|input| {
        let press = input
            .pointer
            .any_pressed()
            .then(|| input.pointer.interact_pos())
            .flatten();
        (press, input.key_pressed(egui::Key::Escape))
    });
    if shown.response.clicked() || dismissed(shown.response.rect, press, escape, written.at, time) {
        written.closed = true;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_report_stays_until_closed() {
        let mut written = Written {
            file: Some("vitral-report-20261208-143005.txt".into()),
            at: 100.0,
            closed: false,
        };
        assert_eq!(written.opacity(100.0), Some(1.0));
        assert_eq!(written.opacity(1000.0), Some(1.0));
        written.closed = true;
        assert_eq!(written.opacity(1000.0), None);
    }

    #[test]
    fn a_press_elsewhere_or_escape_closes_it() {
        let card = Rect::from_min_size(Pos2::new(100.0, 400.0), Vec2::new(300.0, 80.0));
        let outside = Some(Pos2::new(50.0, 50.0));
        let inside = Some(Pos2::new(200.0, 440.0));
        assert!(dismissed(card, outside, false, 100.0, 101.0));
        assert!(dismissed(card, None, true, 100.0, 100.0));
        // A press on the card closes it through its own click instead.
        assert!(!dismissed(card, inside, false, 100.0, 101.0));
        assert!(!dismissed(card, None, false, 100.0, 101.0));
        // The click that asked for the report does not close it.
        assert!(!dismissed(card, outside, false, 100.0, 100.1));
    }

    #[test]
    fn a_failure_shows_a_few_seconds_then_fades() {
        let written = Written {
            file: None,
            at: 100.0,
            closed: false,
        };
        assert_eq!(written.opacity(109.0), Some(1.0));
        assert!(written.opacity(109.75).is_some_and(|o| o < 1.0));
        assert_eq!(written.opacity(110.0), None);
    }
}
