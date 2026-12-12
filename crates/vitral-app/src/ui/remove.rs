// SPDX-License-Identifier: AGPL-3.0-only
//! Removing Vitral from this computer, the last of the advanced options
//! (Windows): a button, then, in the window itself, what it removes, with
//! *Remove* and *Cancel*; while it runs, that it does; then how it went.

use eframe::egui::{RichText, Ui};

use super::prepare::row;
use crate::activation::Outcome;
use crate::share::Share;
use crate::texts::Texts;
use crate::theme;
use crate::ui::widgets;

/// The row that removes Vitral, where there is something to remove.
pub fn options(ui: &mut Ui, texts: &Texts, share: &mut Share) {
    if !share.removable() {
        return;
    }
    let t = &texts.uninstall;
    let asking = ui.make_persistent_id("remove vitral: asking");
    let confirming = ui.data(|d| d.get_temp::<bool>(asking)).unwrap_or(false);
    let ctx = ui.ctx().clone();
    let wake = move || ctx.request_repaint();
    row(ui, "", |ui| {
        ui.vertical(|ui| {
            if share.removing() {
                ui.label(note(t.removing, theme::DIM));
                return;
            }
            if confirming {
                ui.label(note(t.confirm, theme::DIM));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if widgets::secondary(ui, t.remove).clicked() {
                        ui.data_mut(|d| d.remove::<bool>(asking));
                        share.remove_from_computer(wake);
                    }
                    if widgets::secondary(ui, t.cancel).clicked() {
                        ui.data_mut(|d| d.remove::<bool>(asking));
                    }
                });
                return;
            }
            if widgets::secondary(ui, t.button).clicked() {
                ui.data_mut(|d| d.insert_temp(asking, true));
            }
            let said = match share.removed {
                Some(Outcome::Ready) => t.done,
                Some(Outcome::Restart) => t.restart,
                Some(Outcome::Failed) => t.failed,
                None => return,
            };
            ui.label(note(said, theme::FAINT));
        });
    });
}

/// A short text under or beside the buttons.
fn note(text: &str, color: eframe::egui::Color32) -> RichText {
    RichText::new(text).font(theme::label(11.0)).color(color)
}
