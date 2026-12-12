// SPDX-License-Identifier: AGPL-3.0-only
//! A device in the list of those that show the desktop, as a card: its
//! picture and name; on the right a small speaker where the sound is, a
//! "USB" tag while it is linked by a cable, a dot that is green while it
//! shows the screen, and for a paired device the triangle that opens its
//! settings ([`super::settings`]). Its frame holds the settings too, once
//! open. Forgetting a device asks first ([`forget`]).

use eframe::egui::{
    self, Align, CursorIcon, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};

use crate::share::Sound;
use crate::texts::Texts;
use crate::theme;
use crate::ui::{align, blocks, choices, icons, news, widgets};

/// The height of a card's head, and the room inside its frame on either
/// side.
pub(super) const HEIGHT: f32 = 56.0;
pub(super) const PAD: f32 = 16.0;
/// The room between the pieces on the right of a card, and the width of
/// its dot and of the triangle's slot.
const GAP: f32 = 12.0;
const MARK: f32 = 8.0;

/// What a device's card shows of it: its name, whether it shows the
/// screen now and is linked by a USB cable, the sound there, and its
/// fingerprint, for a paired one, whose settings it opens.
pub(super) struct Of<'a> {
    pub name: &'a str,
    pub connected: bool,
    pub disabled: bool,
    pub usb: bool,
    pub sound: Option<Sound>,
    pub id: Option<&'a str>,
}

/// Draws a card's head in `rect`, its settings `open` or not; returns its
/// response, clicked for one that opens settings.
pub(super) fn head(ui: &mut Ui, texts: &Texts, of: &Of<'_>, rect: Rect, open: bool) -> Response {
    let sense = if of.id.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let key = ui.make_persistent_id(("device card", of.name));
    let mut response = ui.interact(rect, key, sense);
    if of.id.is_some() {
        response = response.on_hover_cursor(CursorIcon::PointingHand);
    }
    let painter = ui.painter_at(rect);
    if response.hovered() && of.id.is_some() {
        painter.rect_filled(rect.shrink(1.0), 0.0, theme::CELL_HOVER);
    }
    let middle = rect.center().y.round();
    let tone = if of.connected {
        theme::WHITE
    } else {
        theme::DIM
    };
    // The device's picture, 24 points, its blocks centred on the row.
    let picture = Pos2::new(rect.left() + PAD + 12.0, middle);
    blocks::centred(&painter, icons::device(of.name), picture, 1.0, tone);
    // From the right, each GAP from the next: the triangle, its blocks'
    // right edge on the card's inner edge, in a slot as wide as the dot,
    // so that nothing moves as it turns; the dot; the tag; the speaker.
    let mut right = rect.right() - PAD;
    if of.id.is_some() {
        let mark = if open {
            &icons::UNFOLDED
        } else {
            &icons::FOLDED
        };
        let color = if open || response.hovered() {
            theme::WHITE
        } else {
            theme::DIM
        };
        blocks::from_right(&painter, mark, Pos2::new(right, middle), 1.0, color);
        right -= MARK + GAP;
    }
    let dot = if of.connected {
        theme::OK
    } else {
        theme::FAINT
    };
    painter.rect_filled(news::dot(Pos2::new(right - MARK / 2.0, middle)), 0.0, dot);
    right -= MARK + GAP;
    if of.disabled {
        right = tag(&painter, Pos2::new(right, middle), texts.screen_paused_tag).left() - GAP;
    }
    if of.usb {
        right = tag(&painter, Pos2::new(right, middle), "USB").left() - GAP;
    }
    let speaker = match of.sound {
        Some(Sound::Plays) => Some((&icons::SPEAKER, theme::WHITE, texts.sound_here)),
        Some(Sound::Muted) => Some((&icons::MUTED, theme::DIM, texts.sound_muted)),
        None => None,
    };
    if let Some((icon, color, what)) = speaker {
        let at = Pos2::new(right, middle);
        blocks::from_right(&painter, icon, at, 1.0, color);
        let wide = blocks::ink_size(icon, 1.0).x;
        let area = Rect::from_min_max(at - Vec2::new(wide, 8.0), at + Vec2::new(0.0, 8.0));
        ui.interact(area, key.with("speaker"), Sense::hover())
            .on_hover_text(what);
        right -= wide + GAP;
    }
    // The name, in what room is left, cut short only where it must be.
    let left = rect.left() + PAD + 24.0 + GAP;
    let room = right - left;
    let name = fitted_name(&painter, of.name, room);
    align::text(
        &painter,
        Pos2::new(left, middle),
        Align::Min,
        &name,
        theme::text(15.0),
        tone,
    );
    response
}

/// `name` whole where it fits `room` at the card's size, else cut with an
/// ellipsis.
fn fitted_name(painter: &egui::Painter, name: &str, room: f32) -> String {
    let wide = |text: &str| {
        painter
            .layout_no_wrap(text.to_owned(), theme::text(15.0), theme::WHITE)
            .size()
            .x
    };
    let mut keep = name.chars().count();
    let mut shown = name.to_owned();
    while keep > 1 && wide(&shown) > room {
        keep -= 1;
        shown = choices::shorten(name, keep);
    }
    shown
}

/// A card's frame around `whole`, its head and its settings: black, with
/// a rule round it, lighter while its settings are open, and one between
/// its head (`head`) and the settings. A shape, to set under what the card
/// drew once its height is known.
pub(super) fn frame(whole: Rect, head: Rect, open: bool) -> Shape {
    let border = if open { theme::DIM } else { theme::RULE };
    let mut shapes = vec![Shape::rect_filled(whole, 0.0, theme::BLACK)];
    if open {
        let line = Rect::from_min_max(
            Pos2::new(head.left() + PAD, head.bottom() - 1.0),
            Pos2::new(head.right() - PAD, head.bottom()),
        );
        shapes.push(Shape::rect_filled(line, 0.0, theme::RULE));
    }
    shapes.push(Shape::rect_stroke(
        whole,
        0.0,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    ));
    Shape::Vec(shapes)
}

/// `text` in a small square box, its right edge at `right`, centred on
/// its height, upper case, as "USB" for a device linked by a cable;
/// returns the box.
fn tag(painter: &egui::Painter, right: Pos2, text: &str) -> Rect {
    let words = crate::texts::caps(text);
    let wide = painter
        .layout_no_wrap(words.clone(), theme::label(10.0), theme::DIM)
        .size()
        .x;
    let size = Vec2::new((wide + 12.0).round(), 20.0);
    let rect = Rect::from_min_size(Pos2::new(right.x - size.x, right.y - size.y / 2.0), size);
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, theme::RULE), StrokeKind::Inside);
    align::text(
        painter,
        rect.center(),
        Align::Center,
        &words,
        theme::label(10.0),
        theme::DIM,
    );
    rect
}

/// The button that forgets device `id`, its left edge at `left`, centred
/// on its height. It opens a small box under it that asks first, and says
/// the device will have to pair again; true once the user answers yes. A
/// click elsewhere, or Escape, closes the box.
pub(super) fn forget(ui: &mut Ui, texts: &Texts, id: &str, left: Pos2) -> bool {
    let key = ui.make_persistent_id(("forget device", id));
    // For pictures of the window: `VITRAL_APP_FORGET` opens the box.
    let was: bool = ui
        .data(|d| d.get_temp(key))
        .unwrap_or_else(|| std::env::var_os("VITRAL_APP_FORGET").is_some());
    let mut open = was;
    let clicked = choices::action(ui, left, key.with("button"), texts.forget);
    if clicked {
        open = !open;
    }
    let width = widgets::segment_width(ui, texts.forget);
    let button = Rect::from_min_size(
        Pos2::new(left.x, left.y - widgets::SEGMENT_HEIGHT / 2.0),
        Vec2::new(width, widgets::SEGMENT_HEIGHT),
    );
    let mut yes = false;
    if open {
        let (answer, elsewhere) = ask(ui.ctx(), texts, key, button);
        yes = answer == Some(true);
        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if answer.is_some() || escape || (elsewhere && !clicked) {
            open = false;
        }
    }
    ui.data_mut(|d| d.insert_temp(key, open));
    yes
}

/// The width of the box that asks before forgetting.
const ASK_WIDTH: f32 = 304.0;

/// The box that asks before forgetting, under the button `below`, its
/// left edge level with it: the question, what it means, and the answers.
/// Returns the answer, if one was given, and whether the user clicked
/// outside the box.
fn ask(ctx: &egui::Context, texts: &Texts, key: egui::Id, below: Rect) -> (Option<bool>, bool) {
    let at = Pos2::new(below.left(), below.bottom() + 8.0);
    let frame = egui::Frame::NONE
        .fill(theme::CELL)
        .stroke(Stroke::new(1.0, theme::DIM))
        .inner_margin(16);
    let shown = egui::Area::new(key.with("ask"))
        .order(egui::Order::Foreground)
        .fixed_pos(at)
        .show(ctx, |ui| {
            frame
                .show(ui, |ui| {
                    ui.set_width(ASK_WIDTH - 2.0 * 16.0 - 2.0);
                    let question = egui::RichText::new(texts.forget_question)
                        .font(theme::headline(16.0))
                        .color(theme::WHITE);
                    ui.label(question);
                    ui.add_space(-4.0);
                    let body = egui::RichText::new(texts.forget_confirm)
                        .font(theme::text(13.0))
                        .color(theme::DIM);
                    ui.label(body);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if widgets::primary(ui, texts.forget_yes).clicked() {
                            return Some(true);
                        }
                        widgets::secondary(ui, texts.cancel)
                            .clicked()
                            .then_some(false)
                    })
                    .inner
                })
                .inner
        });
    let elsewhere = shown.response.clicked_elsewhere();
    (shown.inner, elsewhere)
}
