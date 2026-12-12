// SPDX-License-Identifier: AGPL-3.0-only
//! The screen for using this computer as a screen: a headline, where to
//! connect as the rows of a sheet, the pairing code when asked, and whose
//! screen it shows; the laptop in a column of its own, and a bar at the
//! bottom of the window with the button that starts or stops.

use eframe::egui::{RichText, Ui, UiBuilder};

use crate::receive::{self, Receive, Receiving, PORT};
use crate::texts::Texts;
use crate::theme;
use crate::ui::figure::{self, Laptop};
use crate::ui::{bar, home, more, prepare, widgets};

pub enum Action {
    Back,
    Start,
    Stop,
}

/// The widest what the screen says gets, as the sheet of sharing.
const SHEET: f32 = 560.0;
/// The room kept beside the address for the button that copies it.
const COPY_ROOM: f32 = 100.0;

pub fn show(ui: &mut Ui, texts: &Texts, receive: &mut Receive, time: f64) -> Option<Action> {
    let start = ui.cursor().top();
    let receiving = receive.receiving.as_ref();
    home::header(ui, receiving.map(|r| status(texts, r)));
    let split = bar::split(ui);
    let (left, column) = figure::split(ui, start, &split);
    let mut action = None;
    ui.scope_builder(UiBuilder::new().max_rect(left), |ui| {
        more::area(ui, "receive", |ui| {
            ui.set_max_width(SHEET.min(ui.available_width()));
            action = content(ui, texts, receive, time);
        });
    });
    let laptop = match receiving {
        Some(r) if r.ended => Laptop::Still,
        Some(r) if r.showing.is_some() => Laptop::Showing,
        Some(_) => Laptop::Waiting,
        None => Laptop::Still,
    };
    let (painter, rect, _) = figure::frame(ui, column);
    figure::laptop(&painter, rect, time, laptop);
    bar::show(ui, &split, |ui| {
        if receiving.is_some() {
            if widgets::secondary(ui, texts.stop).clicked() {
                action = Some(Action::Stop);
            }
        } else if prepare::start_button(ui, texts.start_receiving).clicked() {
            action = Some(Action::Start);
        }
    });
    action
}

/// What the header says while receiving, and whether it is live.
fn status<'a>(texts: &'a Texts, r: &Receiving) -> (&'a str, bool) {
    match (&r.showing, r.ended) {
        (_, true) => (texts.ended, false),
        (Some(_), _) => (texts.live, true),
        (None, _) => (texts.receive_waiting, false),
    }
}

/// The way back, before receiving; the headline, or the code to type;
/// where to connect; and what went wrong.
fn content(ui: &mut Ui, texts: &Texts, receive: &Receive, time: f64) -> Option<Action> {
    let mut action = None;
    // While receiving there is no way back, but its room stays, so that
    // nothing moves when receiving starts.
    let back = ui
        .scope(|ui| {
            if receive.receiving.is_some() {
                ui.set_invisible();
            }
            widgets::back(ui, texts.back)
        })
        .inner;
    if back.clicked() && receive.receiving.is_none() {
        action = Some(Action::Back);
    }
    ui.add_space(28.0);
    match &receive.receiving {
        None => {
            widgets::section_label(ui, texts.receive_title);
            ui.add_space(12.0);
            let (first, second) = texts.receive_headline;
            widgets::headline_fitted(ui, first, second, 44.0);
        }
        Some(r) => match (&r.code, &r.showing) {
            (Some(code), _) => {
                widgets::section_label(ui, texts.receive_code);
                ui.add_space(12.0);
                widgets::code_display(ui, code);
            }
            (None, Some(name)) => {
                widgets::section_label(ui, texts.live);
                ui.add_space(12.0);
                widgets::headline_fitted(ui, texts.receive_connected, name, 44.0);
            }
            (None, None) => {
                widgets::section_label(ui, texts.receive_title);
                ui.add_space(12.0);
                let (first, second) = texts.receive_ready;
                widgets::headline_fitted(ui, first, second, 44.0);
            }
        },
    }
    ui.add_space(30.0);
    sheet(ui, texts, time);
    if let Some(error) = &receive.error {
        ui.add_space(16.0);
        widgets::notice(ui, texts.missing, error, "");
    }
    if let Some((trouble, words)) = receive.receiving.as_ref().and_then(|r| r.problem.as_ref()) {
        ui.add_space(16.0);
        let (title, body) = trouble.words(&texts.troubles);
        widgets::notice(ui, &title, &body, words);
    }
    ui.add_space(16.0);
    action
}

/// Where to connect, as the rows of a sheet: this computer's address, with
/// the button that copies it, and the command that connects from Linux.
fn sheet(ui: &mut Ui, texts: &Texts, time: f64) {
    let address = receive::local_address()
        .map_or_else(|| format!("<ip>:{PORT}"), |ip| format!("{ip}:{PORT}"));
    prepare::numbered(ui, Some(1), texts.receive_address, |ui| {
        widgets::centred_row(ui, widgets::SEGMENT_HEIGHT, |ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            // Large, or smaller where a long address and its button would
            // not fit the row.
            let wide = ui
                .painter()
                .layout_no_wrap(address.clone(), theme::label(24.0), theme::WHITE)
                .size()
                .x;
            let room = ui.available_width() - COPY_ROOM;
            let size = widgets::fitted(24.0, wide, room, 14.0);
            ui.label(
                RichText::new(&address)
                    .font(theme::label(size))
                    .color(theme::WHITE),
            );
            widgets::copy_button(ui, texts, &address, time);
        });
    });
    prepare::numbered(ui, Some(2), texts.receive_command, |ui| {
        widgets::centred_row(ui, widgets::SEGMENT_HEIGHT, |ui| {
            ui.label(
                RichText::new(format!("vitral-display --connect {address}"))
                    .font(theme::label(12.0))
                    .color(theme::DIM),
            );
        });
    });
}
