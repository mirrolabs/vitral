// SPDX-License-Identifier: AGPL-3.0-only
//! The screen for sharing this screen: settings before ([`prepare`]); then
//! two things, the QR code, large, on the left ([`scan`]), and the devices
//! as cards on the right, each opening its settings when clicked, with the
//! news in one line each under them. Stopping and what is seldom needed
//! sit in the header ([`menu`]). The pairing code when a device asks. While
//! no device shows the screen, now and then, the note that asks to support
//! the project, under the devices ([`support`]).

use eframe::egui::{self, Id, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};

use crate::share::{Sender, Share, Sharing, Target};
use crate::support::Answer;
use crate::texts::Texts;
use crate::theme;
use crate::ui::menu::{self, Asked, Offers};
use crate::ui::news::{self, Mark, News, Seen};
use crate::ui::panels::Panels;
use crate::ui::{
    blocks, device, home, more, network, prepare, scan, settings, support, usb, widgets,
};

/// What the user asked for.
pub enum Action {
    Back,
    Start,
    Stop,
    /// Activate the extra screens (Windows): install the driver.
    Activate,
    /// Repair the extra screens while sharing: install their driver again,
    /// which starts it again, then share again.
    Repair,
    /// Let devices through the firewall (Windows or Linux).
    AllowNetwork,
    /// Open Vitral on a connected Android ADB device over USB in one click.
    OpenAdb {
        serial: String,
        model: String,
    },
    /// Install Google Platform Tools (`adb`) in one click (Windows `winget`).
    InstallAdb,
    /// Write a problem report, from the menu ([`crate::report`]).
    Report,
    /// The answer to the note that asks to support the project, or
    /// "Support" in the menu.
    Support(Answer),
}

/// The room between the two columns, and between cards.
const BETWEEN: f32 = 48.0;
const CARDS: f32 = 8.0;
/// The room above the note that asks to support the project, under the
/// cards and their own room.
const NOTE: f32 = 16.0;

/// Draws the screen, with the note that asks to support the project
/// where `note`.
pub fn show(
    ui: &mut Ui,
    texts: &Texts,
    share: &mut Share,
    note: bool,
    time: f64,
) -> Option<Action> {
    let seen = share.network_seen.seen();
    let has_firewall_fix =
        Sender::HERE == Sender::Windows || seen.and_then(|s| s.linux_firewall).is_some();
    let network = network::State {
        running: share.allowing_network(),
        done: share.network_done,
        allowed: seen.and_then(|s| s.allowed),
        public: seen.is_some_and(|s| s.public),
    };
    let repairs = share.bundled_driver && !share.activating();
    let usb_monitor = &share.usb;
    match &mut share.sharing {
        None => prepare::show(ui, texts, share, time),
        Some(sharing) => running(
            ui,
            texts,
            sharing,
            usb_monitor,
            (network, has_firewall_fix, repairs, note),
            time,
        ),
    }
}

/// While sharing: the header with the status, Stop and the menu; the code
/// to scan on the left; the devices on the right, scrolling where they do
/// not fit.
fn running(
    ui: &mut Ui,
    texts: &Texts,
    sharing: &mut Sharing,
    usb_monitor: &crate::usb_connect::Monitor,
    (network, has_firewall_fix, repairs, note): (network::State, bool, bool, bool),
    time: f64,
) -> Option<Action> {
    let bar = home::header(ui, None);
    let browsers = sharing.target == Target::Browsers;
    let offers = Offers {
        stats: sharing.stats,
        network: has_firewall_fix && browsers,
    };
    let mut action = match menu::header(ui, texts, bar, status(texts, sharing), &offers) {
        Some(Asked::Stop) => Some(Action::Stop),
        Some(Asked::AllowNetwork) => Some(Action::AllowNetwork),
        Some(Asked::Report) => Some(Action::Report),
        Some(Asked::Support) => Some(Action::Support(Answer::Support)),
        None => None,
    };
    let whole = ui.max_rect();
    let area = Rect::from_min_max(
        Pos2::new(whole.left(), ui.cursor().top()),
        Pos2::new(whole.right(), whole.bottom().min(ui.clip_rect().bottom())),
    );
    let width = scan::QR.min((area.width() - BETWEEN) * 0.42).floor();
    let left = Rect::from_min_size(area.min, Vec2::new(width, area.height()));
    ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
        let firewall = (network, has_firewall_fix);
        if let Some(asked) = left_column(ui, texts, sharing, usb_monitor, firewall, time) {
            action = Some(asked);
        }
    });
    // The news in a slot of its own at the foot of the right column, at
    // the bottom of the window, as a status line: the lines cover nothing
    // and push nothing. Above them, the devices scroll where they do not
    // fit.
    let foot = area.bottom();
    let right = Rect::from_min_max(
        Pos2::new(left.right() + BETWEEN, area.top()),
        Pos2::new(area.right(), foot),
    );
    let slot = Rect::from_min_max(
        Pos2::new(right.left(), foot - slot_height(sharing, repairs)),
        right.max,
    );
    let cards = Rect::from_min_max(right.min, Pos2::new(right.right(), slot.top() - 16.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(cards), |ui| {
        more::area(ui, "sharing devices", |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            devices(ui, texts, sharing, time);
            if note {
                ui.add_space(NOTE);
                if let Some(answer) = support::note(ui, texts) {
                    action = Some(Action::Support(answer));
                }
            }
        });
    });
    ui.scope_builder(egui::UiBuilder::new().max_rect(slot), |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        if lines(ui, texts, sharing, repairs, time) {
            action = Some(Action::Repair);
        }
    });
    ui.advance_cursor_after_rect(area);
    // Match `bar::show`: remove the trailing item spacing so a screen that
    // fits the window never triggers a phantom vertical scroll bar.
    ui.add_space(-ui.spacing().item_spacing.y);
    if sharing.asking {
        scan::pairing(ui.ctx(), texts, sharing);
    }
    action
}

/// What the header says of sharing, and whether it is live.
fn status<'a>(texts: &'a Texts, sharing: &Sharing) -> (&'a str, bool) {
    if sharing.ended.is_some() {
        (texts.ended, false)
    } else if sharing.address.is_none() {
        (texts.starting, false)
    } else if sharing.live() {
        (texts.live, true)
    } else {
        (texts.waiting_devices, false)
    }
}

/// The left column: the code to scan, and under it, for browsers, the USB
/// bar and the firewall's help, where they apply. `firewall` is the state
/// of the network check and whether this computer can let devices through.
fn left_column(
    ui: &mut Ui,
    texts: &Texts,
    sharing: &mut Sharing,
    usb_monitor: &crate::usb_connect::Monitor,
    (network, has_firewall_fix): (network::State, bool),
    time: f64,
) -> Option<Action> {
    let mut action = None;
    let browsers = sharing.target == Target::Browsers;
    scan::column(ui, texts, sharing, time);
    if browsers && sharing.address.is_some() {
        match usb::bar(ui, texts, usb_monitor) {
            Some(usb::Action::OpenAdb { serial, model }) => {
                action = Some(Action::OpenAdb { serial, model });
            }
            Some(usb::Action::InstallAdb) => {
                action = Some(Action::InstallAdb);
            }
            None => {}
        }
    }
    // Show firewall diagnostic while waiting for a device, or whenever
    // the firewall is actively blocking incoming connections.
    let show_firewall = browsers
        && sharing.address.is_some()
        && (sharing.devices.is_empty() || network.allowed == Some(false));
    if has_firewall_fix && show_firewall {
        ui.add_space(8.0);
        if network::help(ui, texts, network) {
            action = Some(Action::AllowNetwork);
        }
    }
    action
}

/// The devices as cards, and the settings of the one opened under it.
fn devices(ui: &mut Ui, texts: &Texts, sharing: &mut Sharing, time: f64) {
    let shown = sharing.devices.iter().filter(|d| d.connected).count();
    let label = match shown {
        0 => texts.devices.to_owned(),
        n => format!("{} · {n}", texts.devices),
    };
    widgets::section_label(ui, &label);
    ui.add_space(16.0);
    if sharing.devices.is_empty() {
        waiting(ui, texts, time);
        ui.add_space(CARDS);
    }
    let mut panels = Panels::load(ui, Panels::default);
    scripted_panels(ui, sharing, &mut panels);
    panels.keep(sharing.devices.iter().filter_map(|d| d.id.as_deref()));
    // Settings just opened, or their "More options" just unfolded, come
    // into sight: where the card is taller than the room, its foot.
    let reveal = Id::unique("vitral reveal settings");
    let revealing: Option<bool> = ui.data_mut(|d| d.remove_temp(reveal));
    let (mut set, mut power, mut forgotten) = (Vec::new(), None, None);
    for (index, device) in sharing.devices.iter().enumerate() {
        let id = device.id.as_deref();
        let of = device::Of {
            name: &device.name,
            connected: device.connected,
            disabled: device.disabled,
            usb: device.usb && device.connected,
            sound: sharing.sound_of(device),
            id,
        };
        let open = id.is_some_and(|id| panels.is_open(id));
        let background = ui.painter().add(Shape::Noop);
        let (head, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), device::HEIGHT),
            Sense::hover(),
        );
        let clicked = device::head(ui, texts, &of, head, open).clicked();
        if let (true, Some(id)) = (open, id) {
            let of = settings::Of {
                id,
                connected: device.connected,
                disabled: device.disabled,
                extends: sharing.extends,
                mirror: device.mirror,
                monitor: device.monitor.as_deref(),
                monitors: &sharing.monitors,
                scale: device.scale,
                auto: crate::share::devices::auto_scale(&device.name),
                cursor: device.cursor,
                smooth: device.smooth,
                sound: (of.sound, device.takes_sound, device.sound_on),
            };
            let chosen = settings::panel(ui, texts, &of, panels.more(id));
            if chosen.more {
                panels.toggle_more();
                if panels.more(id) {
                    ui.data_mut(|d| d.insert_temp(reveal, true));
                }
            }
            if let Some(enable) = chosen.power {
                power = Some((index, enable));
            }
            if chosen.forget {
                forgotten = Some(index);
            }
            set.push((index, chosen));
        }
        if let (true, Some(id)) = (clicked, id) {
            panels.toggle(id);
            if panels.is_open(id) {
                ui.data_mut(|d| d.insert_temp(reveal, false));
            }
        }
        let card = Rect::from_min_max(head.min, Pos2::new(head.right(), ui.cursor().top()));
        ui.painter()
            .set(background, device::frame(card, head, open));
        if let (true, Some(foot)) = (open, revealing) {
            ui.scroll_to_rect(card, foot.then_some(egui::Align::Max));
        }
        ui.add_space(CARDS);
    }
    apply_settings(sharing, set, power, forgotten);
    panels.store(ui);
}

/// For pictures of the window: `VITRAL_APP_SETTINGS` opens the settings of
/// the first paired device once it connects, `VITRAL_APP_MORE` their "More
/// options" too.
fn scripted_panels(ui: &mut Ui, sharing: &Sharing, panels: &mut Panels) {
    let first = sharing.devices.iter().find_map(|d| d.id.as_deref());
    let scripted = Id::unique("vitral panels scripted");
    if first.is_some() && !ui.data(|d| d.get_temp::<bool>(scripted).unwrap_or(false)) {
        let env = |name| std::env::var_os(name).is_some();
        if env("VITRAL_APP_SETTINGS") || env("VITRAL_APP_MORE") {
            *panels = Panels::opened(first, env("VITRAL_APP_MORE"));
        }
        ui.data_mut(|d| d.insert_temp(scripted, true));
    }
}

/// Applies what the settings open chose, `set` by device index; then turns
/// device `power.0` on or off, or forgets device `forgotten`.
fn apply_settings(
    sharing: &mut Sharing,
    set: Vec<(usize, settings::Chosen)>,
    power: Option<(usize, bool)>,
    forgotten: Option<usize>,
) {
    for (index, picked) in set {
        if let Some((mirror, monitor)) = picked.shows {
            sharing.set_shows(index, mirror, monitor);
        }
        if let Some(percent) = picked.scale {
            sharing.set_scale(index, percent);
        }
        if let Some(percent) = picked.cursor {
            sharing.set_cursor(index, percent);
        }
        if let Some(on) = picked.smooth {
            sharing.set_smooth(index, on);
        }
        if let Some(on) = picked.sound.on {
            sharing.set_sound_on(index, on);
        }
        if picked.sound.play_here {
            sharing.play_here(index);
        }
    }
    // Last: turning off an already-disconnected screen or forgetting may remove it from the list.
    if let Some(index) = forgotten {
        sharing.forget(index);
    } else if let Some((index, enable)) = power {
        if enable {
            sharing.turn_on(index);
        } else {
            sharing.turn_off(index);
        }
    }
}

/// The card shown while no device has connected: a spinner, and so said.
fn waiting(ui: &mut Ui, texts: &Texts, time: f64) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), device::HEIGHT),
        Sense::hover(),
    );
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, theme::BLACK);
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, theme::RULE), StrokeKind::Inside);
    let middle = rect.center().y.round();
    blocks::spinner(
        painter,
        Pos2::new(rect.left() + device::PAD + 12.0, middle),
        18.0,
        time,
    );
    crate::ui::align::text(
        painter,
        Pos2::new(rect.left() + device::PAD + 36.0, middle),
        egui::Align::Min,
        texts.waiting_devices,
        theme::text(14.0),
        theme::DIM,
    );
}

/// Video that cannot be coded, if so: a video that plays uncoded (true),
/// or no encoder at all. How it goes otherwise is the sender's business,
/// not the user's.
fn video_uncoded(sharing: &Sharing) -> Option<bool> {
    match &sharing.codecs {
        Some(Some(_)) if sharing.video_uncoded => Some(true),
        Some(None) => Some(false),
        _ => None,
    }
}

/// What is said of video that cannot be coded, if so.
fn video_trouble<'a>(texts: &'a Texts, sharing: &Sharing) -> Option<&'a str> {
    video_uncoded(sharing).map(|playing| {
        if playing {
            texts.video_uncoded
        } else {
            texts.no_encoder
        }
    })
}

/// Whether the problem's line has the button that repairs the extra
/// screens.
fn repair_offered(sharing: &Sharing, repairs: bool) -> bool {
    repairs
        && sharing
            .problem
            .as_ref()
            .is_some_and(|(t, _)| t.repairable())
}

/// The height of the slot of the news: its lines, the latest news's kept
/// whether it shows or not, so that nothing moves as it comes and goes.
fn slot_height(sharing: &Sharing, repairs: bool) -> f32 {
    let mut height = news::LINE;
    if video_uncoded(sharing).is_some() {
        height += news::LINE;
    }
    if sharing.problem.is_some() {
        height += if repair_offered(sharing, repairs) {
            widgets::SEGMENT_HEIGHT
        } else {
            news::LINE
        };
    }
    height
}

/// The news, one line each, from the top of its slot: the last problem,
/// which says more under the pointer, with the button that repairs the
/// extra screens where that helps; video that cannot be coded; and last,
/// level with the address, what just happened, for a few seconds. True
/// when the button is clicked.
fn lines(ui: &mut Ui, texts: &Texts, sharing: &Sharing, repairs: bool, time: f64) -> bool {
    let mut clicked = false;
    if let Some((trouble, words)) = &sharing.problem {
        let (title, body) = trouble.words(&texts.troubles);
        let repair = repair_offered(sharing, repairs).then_some(texts.extend_repair);
        let (said, asked) = news::line(ui, (Mark::Dot(theme::WARN), &title), true, 1.0, repair);
        clicked = asked;
        said.on_hover_ui(|ui| {
            ui.set_max_width(320.0);
            ui.label(egui::RichText::new(body.as_str()).font(theme::text(13.0)));
            if !words.is_empty() {
                ui.label(
                    egui::RichText::new(words.as_str())
                        .font(theme::label(10.5))
                        .color(theme::FAINT),
                );
            }
        });
    }
    if let Some(trouble) = video_trouble(texts, sharing) {
        news::line(ui, (Mark::Dot(theme::FAINT), trouble), false, 1.0, None);
    }
    let key = Id::unique("vitral news");
    let mut news: News = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    news.look(Seen::of(sharing), texts, time);
    if let Some((item, opacity)) = news.shown(time) {
        news::line(ui, (item.kind.mark(), &item.text), false, opacity, None);
    }
    ui.data_mut(|d| d.insert_temp(key, news));
    clicked
}
