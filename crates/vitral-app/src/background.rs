// SPDX-License-Identifier: AGPL-3.0-only
//! Vitral behind a closed window. Closing the window while it shares or
//! receives hides it instead, behind the icon beside the clock
//! ([`crate::tray`]), which a click turns back into the window; Windows'
//! own small notice above the icon says so, and says when a device connects
//! or leaves meanwhile, with how many screens are connected. With nothing
//! running, or where there is no such icon, closing quits as usual.

use eframe::egui::{self, ViewportCommand};

use crate::texts::Texts;
use crate::tray::{Asked, Tray};

pub struct Background {
    tray: Option<Tray>,
    hidden: bool,
    quitting: bool,
    /// The devices connected at the last look, to tell those that come
    /// and go.
    connected: Vec<String>,
    /// The count last shown on the icon, and in which words.
    shown_count: Option<String>,
}

impl Background {
    pub fn new(ctx: &egui::Context, texts: &Texts) -> Self {
        Self {
            tray: Tray::new(ctx, texts),
            hidden: false,
            quitting: false,
            connected: Vec::new(),
            shown_count: None,
        }
    }

    /// True while the window is hidden behind the tray icon.
    pub fn hidden(&self) -> bool {
        self.hidden
    }

    /// Says the icon's menu in the language chosen.
    pub fn retext(&self, texts: &Texts) {
        if let Some(tray) = &self.tray {
            tray.retext(texts);
        }
    }

    /// Runs with every pass, shown or hidden: what the icon was asked, a
    /// close to turn into hiding, devices that came or went. `busy` while
    /// sharing or receiving, `connected` the devices connected now. Returns
    /// true if sharing and receiving should stop.
    pub fn logic(
        &mut self,
        ctx: &egui::Context,
        texts: &Texts,
        busy: bool,
        connected: Vec<String>,
    ) -> bool {
        let mut stop = false;
        let asked = self.tray.as_ref().map(Tray::asked).unwrap_or_default();
        for what in asked {
            match what {
                Asked::Open => self.open(ctx),
                Asked::Stop => {
                    stop = true;
                    self.open(ctx);
                }
                Asked::Quit => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing && self.hidden && !self.quitting {
            // A close that reaches a hidden window was not the user's: it
            // is recorded, so that it can be traced.
            crate::crash::record(&format!("a close reached the hidden window (busy: {busy})"));
        }
        let count = texts.screens_connected(connected.len());
        if closing && busy && self.tray.is_some() && !self.quitting {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            self.hidden = true;
            self.notice(
                texts.notice_title,
                &format!("{count}. {}", texts.notice_back),
            );
        }
        if self.shown_count.as_ref() != Some(&count) {
            if let Some(tray) = &self.tray {
                tray.show_count(&count);
            }
            self.shown_count = Some(count.clone());
        }
        if self.hidden {
            if !busy {
                // It ended behind the window: the window shows why.
                self.open(ctx);
            }
            for name in self.connected.iter().filter(|n| !connected.contains(n)) {
                self.notice(&texts.notice_left.replace("{device}", name), &count);
            }
            for name in connected.iter().filter(|n| !self.connected.contains(n)) {
                self.notice(&texts.notice_connected.replace("{device}", name), &count);
            }
        }
        self.connected = connected;
        stop
    }

    fn notice(&self, title: &str, text: &str) {
        if let Some(tray) = &self.tray {
            tray.notice(title, text);
        }
    }

    fn open(&mut self, ctx: &egui::Context) {
        self.hidden = false;
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }
}
