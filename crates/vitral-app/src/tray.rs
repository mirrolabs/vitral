// SPDX-License-Identifier: AGPL-3.0-only
//! The icon beside the clock (Windows' notification area): while the window
//! is closed and Vitral still shares or receives, it stays there; a click
//! opens the window again, its menu opens it, stops, or quits, and Windows'
//! own small notice above it says what goes on.
//!
//! Elsewhere there is no such icon, and closing the window quits.

use std::sync::mpsc::{self, Receiver};

use eframe::egui;

use crate::texts::Texts;

/// What the icon was asked (only Windows has the icon).
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    Open,
    Stop,
    Quit,
}

/// The icon and its menu.
pub struct Tray {
    asked: Receiver<Asked>,
    #[cfg(windows)]
    menu: windows::Shown,
}

impl Tray {
    /// Puts the icon beside the clock; `None` where there is no such place
    /// or it cannot be put there, in which case closing the window quits.
    pub fn new(ctx: &egui::Context, texts: &Texts) -> Option<Self> {
        let (tell, asked) = mpsc::channel();
        let ctx = ctx.clone();
        let wake = move |what: Asked| {
            let _ = tell.send(what);
            ctx.request_repaint();
        };
        #[cfg(windows)]
        {
            let menu = windows::Shown::new(texts, wake)?;
            Some(Self { asked, menu })
        }
        #[cfg(not(windows))]
        {
            let _ = (texts, wake, asked);
            None
        }
    }

    /// What was asked since the last call.
    pub fn asked(&self) -> Vec<Asked> {
        self.asked.try_iter().collect()
    }

    /// Shows Windows' small notice above the icon: `title`, then `text`.
    pub fn notice(&self, title: &str, text: &str) {
        #[cfg(windows)]
        self.menu.notice(title, text);
        #[cfg(not(windows))]
        let _ = (title, text);
    }

    /// Says the menu in the language chosen.
    pub fn retext(&self, texts: &Texts) {
        #[cfg(windows)]
        self.menu.retext(texts);
        #[cfg(not(windows))]
        let _ = texts;
    }

    /// Says how many screens are connected: on the icon, when the pointer
    /// rests on it, and atop its menu.
    pub fn show_count(&self, count: &str) {
        #[cfg(windows)]
        self.menu.show_count(count);
        #[cfg(not(windows))]
        let _ = count;
    }
}

#[cfg(windows)]
mod windows {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    use super::Asked;
    use crate::texts::Texts;

    /// The icon shown, and its menu's items.
    pub struct Shown {
        icon: TrayIcon,
        count: MenuItem,
        open: MenuItem,
        stop: MenuItem,
        quit: MenuItem,
    }

    impl Shown {
        pub fn new(
            texts: &Texts,
            wake: impl Fn(Asked) + Send + Sync + Clone + 'static,
        ) -> Option<Self> {
            let count = MenuItem::new(texts.screens_connected(0), false, None);
            let open = MenuItem::new(texts.tray_open, true, None);
            let stop = MenuItem::new(texts.stop, true, None);
            let quit = MenuItem::new(texts.tray_quit, true, None);
            let menu = Menu::new();
            let line = PredefinedMenuItem::separator();
            let line2 = PredefinedMenuItem::separator();
            menu.append_items(&[&count, &line, &open, &stop, &line2, &quit])
                .ok()?;
            let picture = crate::icon();
            let icon = Icon::from_rgba(picture.rgba, picture.width, picture.height).ok()?;
            let shown = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .with_tooltip("Vitral")
                .with_icon(icon)
                .build()
                .ok()?;
            let ids = (open.id().clone(), stop.id().clone(), quit.id().clone());
            let on_menu = wake.clone();
            MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
                if event.id == ids.0 {
                    on_menu(Asked::Open);
                } else if event.id == ids.1 {
                    on_menu(Asked::Stop);
                } else if event.id == ids.2 {
                    on_menu(Asked::Quit);
                }
            }));
            TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    wake(Asked::Open);
                }
            }));
            Some(Self {
                icon: shown,
                count,
                open,
                stop,
                quit,
            })
        }

        pub fn notice(&self, title: &str, text: &str) {
            vitral_win32::notify::notice(self.icon.window_handle() as isize, title, text);
        }

        pub fn show_count(&self, count: &str) {
            self.count.set_text(count);
            let _ = self.icon.set_tooltip(Some(format!("Vitral · {count}")));
        }

        pub fn retext(&self, texts: &Texts) {
            self.open.set_text(texts.tray_open);
            self.stop.set_text(texts.stop);
            self.quit.set_text(texts.tray_quit);
        }
    }
}
