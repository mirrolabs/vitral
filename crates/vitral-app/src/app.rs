// SPDX-License-Identifier: AGPL-3.0-only
//! The application: which screen is shown, and what runs behind it.

use std::time::{Duration, Instant};

use eframe::egui::{self, Frame, Margin, Rect, UiBuilder, Vec2};

use crate::background::Background;
use crate::gnome_extension::GnomeExtension;
use crate::receive::Receive;
use crate::screenshot::Screenshots;
use crate::share::Share;
use crate::support::{self, Answer, Support};
use crate::texts::{self, Language, Texts};
use crate::theme;
use crate::ui::fade::Fade;
use crate::ui::report::Written;
use crate::ui::{blocks, guide, home, receive, share};
use crate::{motion, report};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    /// The guide of the first time.
    Guide,
    Home,
    Share,
    Receive,
}

pub struct App {
    texts: &'static Texts,
    language: Language,
    screen: Screen,
    share: Share,
    receive: Receive,
    started: Instant,
    screenshots: Screenshots,
    /// The height the screen's content took the frame before: the window
    /// scrolls when it is shorter.
    content_height: f32,
    /// What goes on while the window is closed.
    background: Background,
    /// The screen drawn, and how it gives way to `screen`.
    fade: Fade<Screen>,
    /// The use counted on this computer, and the note that asks to
    /// support the project.
    support: Support,
    /// A problem report being written, and what the last came to.
    writing: Option<report::Writing>,
    written: Option<Written>,
    /// Vitral's GNOME Shell extension, installed in the background, and
    /// the notice that says to log in again for it.
    gnome_extension: GnomeExtension,
}

/// Sharing this screen needs `vitral-display`, on Linux, or
/// `vitral-windows`, on Windows.
const CAN_SHARE: bool = cfg!(any(target_os = "linux", windows));

impl App {
    pub fn new(ctx: &egui::Context) -> Self {
        let language = texts::chosen();
        speak(ctx, language);
        let mut app = Self {
            texts: language.texts(),
            language,
            screen: Screen::Home,
            share: Share::default(),
            receive: Receive::default(),
            started: Instant::now(),
            screenshots: Screenshots::from_env(),
            content_height: 0.0,
            background: Background::new(ctx, language.texts()),
            fade: Fade::new(Screen::Home),
            support: Support::default(),
            writing: None,
            written: None,
            gnome_extension: GnomeExtension::start(waker(ctx)),
        };
        // Asked now, in the background, so that the share screen opens at
        // once with the answer ready.
        if CAN_SHARE {
            app.share.find_gpus(waker(ctx));
            app.share.find_driver(waker(ctx));
            app.share.find_monitors(waker(ctx));
        }
        // The settings of the last time, except for scripts, which start
        // with the defaults.
        if std::env::var_os("VITRAL_APP_START").is_none() {
            app.share.recall();
        }
        // For scripts and tests: VITRAL_APP_OPEN=share or receive opens that
        // screen; VITRAL_APP_START also starts at once, with the default
        // settings.
        match std::env::var("VITRAL_APP_OPEN").as_deref() {
            Ok("share") if CAN_SHARE => app.screen = Screen::Share,
            Ok("receive") => app.screen = Screen::Receive,
            _ => {}
        }
        match std::env::var("VITRAL_APP_START").as_deref() {
            Ok("share") if CAN_SHARE => {
                app.screen = Screen::Share;
                app.share.start(waker(ctx));
            }
            Ok("receive") => {
                app.screen = Screen::Receive;
                app.receive.start(waker(ctx));
            }
            _ => {}
        }
        // The guide, the first time, unless a script opens a screen.
        let scripted = std::env::var_os("VITRAL_APP_OPEN").is_some()
            || std::env::var_os("VITRAL_APP_START").is_some();
        if !scripted && !guide_was_seen() {
            app.screen = Screen::Guide;
        }
        // The first screen comes in without the passage between screens.
        app.fade = Fade::new(app.screen);
        motion::start();
        app
    }
}

/// Speaks `language`: its fonts, and its way of writing capitals.
fn speak(ctx: &egui::Context, language: Language) {
    theme::speak(ctx, language);
    texts::speak(language);
}

/// Redraws the window from another thread.
fn waker(ctx: &egui::Context) -> impl Fn() + Send + Clone + 'static {
    let ctx = ctx.clone();
    move || ctx.request_repaint()
}

impl eframe::App for App {
    /// Runs whether the window shows or not: what the programs say, and
    /// what goes on behind a closed window.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.share.update();
        self.share.follow_activation(waker(ctx));
        self.share.keep_checking_network(waker(ctx));
        self.share.keep_checking_usb(waker(ctx));
        self.share.start_again(waker(ctx));
        if self.share.starting_again() {
            ctx.request_repaint_after(crate::share::AGAIN_AFTER);
        }
        if self.share.awaiting_cards() {
            ctx.request_repaint_after(crate::share::CARDS_LOOK_AGAIN);
        }
        self.receive.update();
        let live = self.share.sharing.as_ref().is_some_and(|s| s.live());
        self.support.track(self.share.sharing.is_some(), live);
        let busy = self.share.sharing.is_some() || self.receive.receiving.is_some();
        let mut connected: Vec<String> = self
            .share
            .sharing
            .iter()
            .flat_map(|s| s.devices.iter().filter(|d| d.connected))
            .map(|d| d.name.clone())
            .collect();
        connected.extend(
            self.receive
                .receiving
                .iter()
                .filter_map(|r| r.showing.clone()),
        );
        if self.background.logic(ctx, self.texts, busy, connected) {
            self.share.stop();
            self.receive.stop();
        }
        self.report_written(ctx);
        self.gnome_extension.update();
        // The desktop lists its windows: GNOME runs the extension. A device
        // asked for them before it does: the window says how to have them.
        let sharing = self.share.sharing.as_ref();
        if sharing.and_then(|s| s.windows_listed) == Some(true) {
            self.gnome_extension.done();
        } else if sharing.is_some_and(|s| s.windows_after_login) {
            self.gnome_extension.asked();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.screenshots.update(&ctx, self.started.elapsed());
        let time = self.started.elapsed().as_secs_f64();
        let busy = self.share.sharing.is_some() || self.receive.receiving.is_some();
        // The screen drawn fades out, then the one asked for fades in.
        let (drawn, opacity) = self.fade.at(self.screen, time, motion::wanted());
        if self.fade.moving() {
            ctx.request_repaint();
        }
        let hidden =
            self.background.hidden() || ctx.input(|i| i.viewport().minimized == Some(true));
        let focused = ctx.input(|i| i.viewport().focused == Some(true));
        let frame = Frame::NONE
            .fill(theme::BLACK)
            .inner_margin(Margin::symmetric(40, 28));
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            if !hidden {
                blocks::field(ui.painter(), ui.max_rect().expand(40.0), time, busy);
            }
            // The screen fills the window, or scrolls where the window is
            // shorter than its content; what sits at the bottom stays at the
            // bottom of the whole.
            let viewport = ui.available_size();
            let height = viewport.y.max(self.content_height);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    let area = Rect::from_min_size(ui.cursor().min, Vec2::new(viewport.x, height));
                    let used = ui
                        .scope_builder(UiBuilder::new().max_rect(area), |ui| {
                            ui.multiply_opacity(opacity);
                            self.screen(ui, drawn, &ctx, time);
                            ui.cursor().top() - area.top()
                        })
                        .inner;
                    ui.allocate_rect(area, egui::Sense::hover());
                    self.content_height = used;
                });
        });
        if let Some(written) = &mut self.written {
            if crate::ui::report::notice(&ctx, self.texts, written, time) {
                ctx.request_repaint_after(Duration::from_millis(50));
            } else {
                self.written = None;
            }
        } else if !hidden
            && self.gnome_extension.notice(free(drawn))
            && crate::ui::extension::notice(&ctx, self.texts, free(drawn))
        {
            self.gnome_extension.done();
        }
        blocks::animate(&ctx, hidden, focused, busy);
    }
}

/// True on the screens whose foot is free for a notice: sharing and
/// receiving have their buttons and news there.
fn free(drawn: Screen) -> bool {
    matches!(drawn, Screen::Home | Screen::Guide)
}

impl App {
    /// Draws `drawn`, the screen shown, and takes in what is done on it.
    fn screen(&mut self, ui: &mut egui::Ui, drawn: Screen, ctx: &egui::Context, time: f64) {
        match drawn {
            Screen::Home => {
                let can_extend = self.share.can_extend();
                match home::show(ui, self.texts, self.language, CAN_SHARE, can_extend) {
                    Some(home::Choice::Share) => self.screen = Screen::Share,
                    Some(home::Choice::Receive) => self.screen = Screen::Receive,
                    Some(home::Choice::Guide) => self.screen = Screen::Guide,
                    Some(home::Choice::Report) => self.report(ctx),
                    Some(home::Choice::Language(language)) => {
                        self.language = language;
                        self.texts = language.texts();
                        speak(ctx, language);
                        texts::save(language);
                        self.background.retext(self.texts);
                    }
                    None => {}
                }
            }
            Screen::Guide => {
                if guide::show(ui, self.texts, time) {
                    guide_seen();
                    self.screen = Screen::Home;
                }
            }
            Screen::Share => {
                // The note, only while sharing goes well and no device
                // shows the screen.
                let quiet = self.share.sharing.as_ref().is_some_and(|s| {
                    s.address.is_some() && s.ended.is_none() && !s.asking && !s.live()
                });
                let note = self.support.note(quiet);
                self.share_screen(ui, ctx, note, time);
            }
            Screen::Receive => match receive::show(ui, self.texts, &mut self.receive, time) {
                Some(receive::Action::Back) => self.screen = Screen::Home,
                Some(receive::Action::Start) => self.receive.start(waker(ctx)),
                Some(receive::Action::Stop) => self.receive.stop(),
                None => {}
            },
        }
    }

    /// The sharing screen, and what is done on it.
    fn share_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, note: bool, time: f64) {
        match share::show(ui, self.texts, &mut self.share, note, time) {
            Some(share::Action::Back) => {
                self.share.cancel_start();
                self.share.remember();
                self.screen = Screen::Home;
            }
            Some(share::Action::Start) => self.share.start(waker(ctx)),
            Some(share::Action::Activate) => self.share.activate(waker(ctx)),
            Some(share::Action::Repair) => self.share.repair(waker(ctx)),
            Some(share::Action::AllowNetwork) => self.share.allow_network(waker(ctx)),
            Some(share::Action::OpenAdb { serial, model }) => {
                self.share.open_usb_adb(serial, model, waker(ctx));
            }
            Some(share::Action::InstallAdb) => {
                self.share.install_usb_adb(waker(ctx));
            }
            Some(share::Action::Stop) => self.share.stop(),
            Some(share::Action::Report) => self.report(ctx),
            Some(share::Action::Support(answer)) => {
                if answer == Answer::Support {
                    ctx.open_url(egui::OpenUrl::new_tab(support::DONATE_URL));
                }
                self.support.answer(answer);
            }
            None => {}
        }
    }

    /// Starts a problem report, unless one is being written: while
    /// sharing, the sender first marks in its log what the user saw.
    fn report(&mut self, ctx: &egui::Context) {
        if self.writing.is_some() {
            return;
        }
        let marked = self.share.sharing.as_mut().is_some_and(|s| s.mark_seen());
        let screen = match self.screen {
            Screen::Guide => "guide",
            Screen::Home => "home",
            Screen::Share => "share",
            Screen::Receive => "receive",
        };
        let state = report::state::state(screen, &self.share, &self.receive);
        self.writing = Some(report::Writing::start(state, marked, waker(ctx)));
    }

    /// Once the report is written: the file shown in the file manager, the
    /// page of a new issue opened, and the window says so.
    fn report_written(&mut self, ctx: &egui::Context) {
        let Some(written) = self.writing.as_ref().and_then(report::Writing::done) else {
            return;
        };
        self.writing = None;
        let file = written.ok().map(|file| {
            report::show(&file);
            let name = file
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let page = report::issue::url(env!("CARGO_PKG_VERSION"), &report::system(), &name);
            ctx.open_url(egui::OpenUrl::new_tab(page));
            name
        });
        self.written = Some(Written {
            file,
            at: self.started.elapsed().as_secs_f64(),
            closed: false,
        });
        ctx.request_repaint();
    }
}

/// The file that says the guide was seen.
const GUIDE_SEEN: &str = "guide-seen";

/// True if the guide of the first time was seen.
fn guide_was_seen() -> bool {
    crate::config::file(GUIDE_SEEN).is_some_and(|f| f.exists())
}

/// Remembers that the guide was seen.
fn guide_seen() {
    if let Some(file) = crate::config::file(GUIDE_SEEN) {
        crate::config::write(&file, "1\n");
    }
}
