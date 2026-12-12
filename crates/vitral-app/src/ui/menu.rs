// SPDX-License-Identifier: AGPL-3.0-only
//! The right of the header while sharing: the status, the one discreet
//! control that stops, and a small menu (⋯) of what is seldom needed: the
//! live figures, on Windows the network's permissions, and always the way to
//! report a problem and the way to support the project.

use eframe::egui::{
    self, Align, CursorIcon, Id, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::events::Stats;
use crate::texts::Texts;
use crate::theme;
use crate::ui::{align, blocks, home, icons, panels, smoothness, widgets};

/// What the user asked for in the header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    Stop,
    AllowNetwork,
    /// Write a problem report ([`crate::report`]).
    Report,
    /// Open the donation page.
    Support,
}

impl Asked {
    /// Whether choosing it closes the menu: its items do.
    fn closes_menu(self) -> bool {
        matches!(self, Asked::AllowNetwork | Asked::Report | Asked::Support)
    }
}

/// What the menu holds: the figures, and whether it offers the network's
/// permissions.
pub struct Offers {
    pub stats: Stats,
    pub network: bool,
}

/// The side of the header's square controls, and the room between them.
const SIDE: f32 = 32.0;
const GAP: f32 = 8.0;
/// The width of the menu.
const WIDTH: f32 = 288.0;
/// The room inside the menu, and the height of its lines.
const PAD: f32 = 16.0;
const LINE: f32 = 28.0;

/// Draws the right of the header `bar`: `status`, Stop and the menu's
/// button, and the menu when open. Returns what was asked.
pub fn header(
    ui: &mut Ui,
    texts: &Texts,
    bar: Rect,
    status: (&str, bool),
    offers: &Offers,
) -> Option<Asked> {
    let middle = bar.center().y.round();
    let button = Rect::from_min_size(
        Pos2::new(bar.right() - SIDE, middle - SIDE / 2.0),
        Vec2::splat(SIDE),
    );
    let key = ui.make_persistent_id("sharing menu");
    let was = ui
        .data(|d| d.get_temp::<bool>(key))
        .unwrap_or_else(|| std::env::var_os("VITRAL_APP_MENU").is_some());
    let more = control(ui, key.with("button"), button, was).on_hover_text(texts.menu);
    dots(ui, button, was, more.hovered());
    let mut asked = None;
    let stop = stop(ui, texts, Pos2::new(button.left() - GAP, middle));
    if stop.clicked() {
        asked = Some(Asked::Stop);
    }
    let (status, live) = status;
    home::status(ui, Pos2::new(stop.rect.left() - 24.0, middle), status, live);
    let mut elsewhere = false;
    if was {
        let (chosen, outside) = menu(ui.ctx(), texts, key, button, offers);
        asked = asked.or(chosen);
        elsewhere = outside;
    }
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let chosen = asked.is_some_and(Asked::closes_menu);
    let open = panels::MenuFrame {
        clicked: more.clicked(),
        elsewhere,
        escape,
        chosen,
    }
    .open_after(was);
    ui.data_mut(|d| d.insert_temp(key, open));
    asked
}

/// A square control at `rect`: white while `on`, lighter under the
/// pointer.
fn control(ui: &mut Ui, id: Id, rect: Rect, on: bool) -> Response {
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let fill = if on {
        theme::WHITE
    } else if response.hovered() {
        theme::CELL_HOVER
    } else {
        theme::BLACK
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, fill);
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, theme::RULE), StrokeKind::Inside);
    response
}

/// The menu's mark: three square dots in a row, at the middle of `rect`,
/// dark on the white of an open menu.
fn dots(ui: &Ui, rect: Rect, open: bool, hovered: bool) {
    let color = match (open, hovered) {
        (true, _) => theme::BLACK,
        (false, true) => theme::WHITE,
        (false, false) => theme::DIM,
    };
    let middle = rect.center().round();
    for step in [-8.0, 0.0, 8.0] {
        let dot = Rect::from_center_size(middle + Vec2::new(step, 0.0), Vec2::splat(4.0));
        ui.painter().rect_filled(dot, 0.0, color);
    }
}

/// The control that stops: a small square and the word, outlined, its
/// right edge at `right`, centred on its height.
fn stop(ui: &mut Ui, texts: &Texts, right: Pos2) -> Response {
    let words = crate::texts::caps(texts.stop);
    let wide = ui
        .painter()
        .layout_no_wrap(words.clone(), theme::label(11.0), theme::DIM)
        .size()
        .x;
    // 12 inside either side, the square 8 wide and 8 from the word.
    let width = (12.0 + 8.0 + 8.0 + wide + 12.0).round();
    let rect = Rect::from_min_max(
        Pos2::new(right.x - width, right.y - SIDE / 2.0),
        Pos2::new(right.x, right.y + SIDE / 2.0),
    );
    let response = control(ui, ui.make_persistent_id("stop sharing"), rect, false);
    let color = if response.hovered() {
        theme::WHITE
    } else {
        theme::DIM
    };
    let painter = ui.painter();
    let square = Rect::from_center_size(Pos2::new(rect.left() + 16.0, right.y), Vec2::splat(8.0));
    painter.rect_filled(square, 0.0, color);
    align::text(
        painter,
        Pos2::new(square.right() + 8.0, right.y),
        Align::Min,
        &words,
        theme::label(11.0),
        color,
    );
    response
}

/// The menu, under its button `below`, its right edge level with it.
/// Returns the item chosen, and whether the user clicked outside it.
fn menu(
    ctx: &egui::Context,
    texts: &Texts,
    key: Id,
    below: Rect,
    offers: &Offers,
) -> (Option<Asked>, bool) {
    let at = Pos2::new(below.right() - WIDTH, below.bottom() + GAP);
    let frame = egui::Frame::NONE
        .fill(theme::CELL)
        .stroke(Stroke::new(1.0, theme::DIM))
        .inner_margin(PAD as i8);
    let shown = egui::Area::new(key.with("menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(at)
        .show(ctx, |ui| {
            frame
                .show(ui, |ui| {
                    // The frame's rule is outside its margin: the whole is WIDTH.
                    ui.set_width(WIDTH - 2.0 * PAD - 2.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    widgets::section_label(ui, texts.live);
                    ui.add_space(4.0);
                    for (name, value) in figures(texts, offers.stats) {
                        figure(ui, name, &value);
                    }
                    ui.add_space(8.0);
                    let (rule, _) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                    ui.painter().rect_filled(rule, 0.0, theme::RULE);
                    ui.add_space(8.0);
                    let mut chosen = None;
                    for asked in items(offers) {
                        let response = match asked {
                            Asked::AllowNetwork => item(ui, texts.network_fix, false),
                            Asked::Report => item(ui, texts.report, false),
                            _ => item(ui, texts.support_menu, true),
                        };
                        if response.clicked() {
                            chosen = Some(asked);
                        }
                    }
                    chosen
                })
                .inner
        });
    (shown.inner, shown.response.clicked_elsewhere())
}

/// The items of the menu, in order: the network's permissions where offered,
/// and always the way to report a problem, then the way to support the
/// project, last.
fn items(offers: &Offers) -> Vec<Asked> {
    let mut items = Vec::new();
    if offers.network {
        items.push(Asked::AllowNetwork);
    }
    items.extend([Asked::Report, Asked::Support]);
    items
}

/// The live figures, each with its name: how smooth, the round trip, the
/// data a second.
fn figures(texts: &Texts, s: Stats) -> [(&str, String); 3] {
    // The share of the screen's changes that reached the device: frames
    // a second alone read low on a calm screen, which sends none. Where the
    // sender does not count its changes, the frames a second.
    let smooth = match smoothness::percent(s.fps, s.changed) {
        Some(percent) => format!("{percent} %"),
        None => format!("{:.0} fps", s.fps),
    };
    [
        (texts.fps, smooth),
        (texts.round_trip, format!("{:.0} ms", s.round_trip_ms)),
        (texts.bandwidth, format!("{:.1} Mbit/s", s.mbit)),
    ]
}

/// A figure: its name on the left, its value on the right.
fn figure(ui: &mut Ui, name: &str, value: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), LINE), Sense::hover());
    let painter = ui.painter();
    let middle = rect.center().y;
    align::text(
        painter,
        Pos2::new(rect.left(), middle),
        Align::Min,
        &crate::texts::caps(name),
        theme::label(11.0),
        theme::DIM,
    );
    align::text(
        painter,
        Pos2::new(rect.right(), middle),
        Align::Max,
        value,
        theme::label(13.0),
        theme::WHITE,
    );
}

/// An item of the menu, across its width, lighter under the pointer;
/// with a small cup on the right where `cup`.
fn item(ui: &mut Ui, text: &str, cup: bool) -> Response {
    let height = 36.0;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    let row = rect.expand2(Vec2::new(PAD / 2.0, 0.0));
    if response.hovered() {
        painter.rect_filled(row, 0.0, theme::CELL_HOVER);
    }
    align::text(
        painter,
        rect.left_center(),
        Align::Min,
        text,
        theme::text(14.0),
        theme::WHITE,
    );
    if cup {
        let color = if response.hovered() {
            theme::WHITE
        } else {
            theme::DIM
        };
        // The cup's body level with the words; its steam rises above.
        let at = rect.right_center() - Vec2::new(0.0, icons::SMALL_CUP_BODY);
        blocks::from_right(painter, &icons::SMALL_CUP, at, 1.0, color);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Language;

    #[test]
    fn the_figures_say_their_units() {
        let texts = Language::En.texts();
        let stats = Stats {
            fps: 58.0,
            changed: Some(60.0),
            mbit: 12.44,
            round_trip_ms: 8.2,
        };
        let shown = figures(texts, stats);
        assert_eq!(shown[0].1, "97 %");
        assert_eq!(shown[1].1, "8 ms");
        assert_eq!(shown[2].1, "12.4 Mbit/s");
        assert_eq!(shown.len(), 3, "no figure of how the link is encrypted");
        let calm = Stats {
            changed: None,
            ..stats
        };
        assert_eq!(figures(texts, calm)[0].1, "58 fps");
    }

    #[test]
    fn the_menu_always_offers_a_report_then_support_last() {
        let offers = |network| Offers {
            stats: Stats::default(),
            network,
        };
        assert_eq!(items(&offers(false)), [Asked::Report, Asked::Support]);
        assert_eq!(
            items(&offers(true)),
            [Asked::AllowNetwork, Asked::Report, Asked::Support]
        );
    }

    #[test]
    fn the_menu_s_items_close_it() {
        assert!(Asked::Support.closes_menu());
        assert!(Asked::Report.closes_menu());
        assert!(Asked::AllowNetwork.closes_menu());
        assert!(!Asked::Stop.closes_menu());
    }
}
