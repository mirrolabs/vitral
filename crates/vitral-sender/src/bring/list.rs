// SPDX-License-Identifier: AGPL-3.0-only
//! What one receiver is told of the windows and screens, from the screen
//! that serves it: the list as it sees it (which screen is "here"), when it
//! changed for it, whether a text field has the keyboard on its screen, how
//! it shows the desktop ([`super::options`]), and what it asks.

use std::sync::Arc;
use std::time::Instant;

use vitral_proto::{
    window_request, window_text, ListedScreen, ListedWindow, Message, MAX_LISTED_SCREENS,
    MAX_WINDOWS, MAX_WINDOW_NAME, MAX_WINDOW_TITLE, NO_SCREEN,
};

use super::{Here, Published};

/// The receiver told: its device's fingerprint and name, whether it
/// extends the desktop onto a screen of its own (else it mirrors one), and
/// the size of the picture it is shown.
#[derive(Debug, Clone, Copy)]
pub struct Viewer<'a> {
    pub device: &'a str,
    pub name: &'a str,
    pub extends: bool,
    pub size: Option<(u32, u32)>,
    /// Receiver negotiated `caps::more::INTEGER_SCALE` and accepts
    /// `screen_flags::INTEGER_SCALE` in `ScreenOptions`.
    pub integer_scale: bool,
}

/// The list a receiver was told of, the monitor that was "here" then, and
/// the size of its picture.
type Told = (Arc<Published>, Option<String>, Option<(u32, u32)>);

/// What a receiver was last told, and what it asked since.
#[derive(Default)]
pub struct Sent {
    /// The list it was told of, the monitor that was "here" then, and the
    /// size of its picture.
    list: Option<Told>,
    /// The messages it got from it: the list and its options.
    message: Option<Message>,
    options: Option<Message>,
    focused: bool,
    /// Its requests, taken from its input, to answer.
    pub asked: Vec<Message>,
}

impl Sent {
    /// The monitors of the list it was last told of.
    pub(super) fn told(&self) -> Option<&[super::Monitor]> {
        self.list.as_ref().map(|(p, ..)| p.monitors.as_slice())
    }
}

impl Here {
    /// What to tell `viewer` now: the list where it changed for it, how it
    /// shows the desktop, and whether a text field has the keyboard on this
    /// screen, each where that changed. Its requests are answered first.
    pub fn news(&self, sent: &mut Sent, viewer: Viewer<'_>) -> Vec<Message> {
        let now = Instant::now();
        let here = (self.monitor)();
        let mut again = false;
        for request in std::mem::take(&mut sent.asked) {
            again |= match request {
                Message::ScreenRequest { action, value } => {
                    self.screen_request(sent, viewer, here.as_deref(), (action, value));
                    false
                }
                _ => self.answer(sent, &request, here.as_deref()),
            };
        }
        if again {
            // Told again, whether or not it changed.
            (sent.list, sent.message, sent.options) = (None, None, None);
        }
        let shows = (here.as_deref(), viewer.extends);
        self.desk.showing(viewer.device, viewer.name, shows, now);
        let published = self.desk.published(now);
        // Nothing to tell before the desk first looked: a desktop has a
        // monitor.
        if published.monitors.is_empty() {
            return Vec::new();
        }
        if let Some((known, at, size)) = &sent.list {
            if Arc::ptr_eq(known, &published) && *at == here && *size == viewer.size {
                return Vec::new();
            }
        }
        let mut news = Vec::new();
        let message = list_for(&published, here.as_deref());
        if sent.message.as_ref() != Some(&message) {
            let none = viewer
                .extends
                .then(|| nothing_to_mirror(&published, here.as_deref()));
            if let Some(why) = none.flatten() {
                let program = self.desk.program();
                say!(
                    program,
                    "device {}: nothing to mirror: {why}",
                    viewer.device
                );
            }
            news.push(message.clone());
            sent.message = Some(message);
        }
        let options = self.options_for(&published, here.as_deref(), viewer);
        if sent.options.as_ref() != Some(&options) {
            news.push(options.clone());
            sent.options = Some(options);
        }
        let focused = here.is_some() && published.focus == here;
        if focused != sent.focused {
            news.push(Message::TextFocus { focused });
            sent.focused = focused;
        }
        sent.list = Some((published, here, viewer.size));
        news
    }

    /// Answers a receiver's `WindowRequest`, by the list it was told of:
    /// a window or screen it was not told of is ignored, and said in the
    /// log. True if it asked for the list.
    fn answer(&self, sent: &Sent, request: &Message, here: Option<&str>) -> bool {
        let Message::WindowRequest { action, id, screen } = *request else {
            return false;
        };
        let program = self.desk.program();
        match action {
            window_request::LIST => {
                self.desk.ask();
                return true;
            }
            window_request::BRING => match here {
                Some(monitor) => self.desk.bring(id, monitor),
                None => say!(
                    program,
                    "window {id} cannot come here yet: this screen's monitor is not \
                     known yet"
                ),
            },
            _ => match sent.told().and_then(|m| m.get(usize::from(screen))) {
                Some(m) => self.desk.bring(id, &m.key),
                None => say!(
                    program,
                    "a device asked to move window {id} to screen {screen}, \
                     which it was not told of: ignored"
                ),
            },
        }
        false
    }
}

/// Why a receiver on the monitor `here` has no screen of `published` to
/// mirror, if it has none: the list holds its own screen only.
pub fn nothing_to_mirror(published: &Published, here: Option<&str>) -> Option<String> {
    let listed = &published.monitors[..published.monitors.len().min(MAX_LISTED_SCREENS)];
    if listed.iter().any(|m| Some(m.key.as_str()) != here) {
        return None;
    }
    let keys: Vec<&str> = listed.iter().map(|m| m.key.as_str()).collect();
    Some(format!(
        "the desktop lists no monitor but the one it shows ({})",
        keys.join(", ")
    ))
}

/// The list as a receiver on the monitor `here` sees it: at most
/// [`MAX_LISTED_SCREENS`] screens, the one it shows marked, and at most
/// [`MAX_WINDOWS`] windows, their texts made fit.
pub fn list_for(published: &Published, here: Option<&str>) -> Message {
    let monitors = &published.monitors[..published.monitors.len().min(MAX_LISTED_SCREENS)];
    let screens = monitors
        .iter()
        .map(|m| ListedScreen {
            name: window_text(&m.name, MAX_WINDOW_NAME),
            shown_on: published
                .showing
                .get(&m.key)
                .map_or(String::new(), |names| {
                    window_text(&names.join(", "), MAX_WINDOW_NAME)
                }),
            here: here == Some(m.key.as_str()),
            primary: m.primary,
            own: published.owned.contains(&m.key),
        })
        .collect();
    let windows = published
        .windows
        .iter()
        .take(MAX_WINDOWS)
        .map(|(id, w)| ListedWindow {
            id: *id,
            title: window_text(&w.title, MAX_WINDOW_TITLE),
            app: window_text(&w.app, MAX_WINDOW_NAME),
            screen: w
                .monitor
                .as_ref()
                .and_then(|key| monitors.iter().position(|m| &m.key == key))
                .map_or(NO_SCREEN, |i| i as u8),
            minimized: w.minimized,
            elevated: w.elevated,
        })
        .collect();
    Message::WindowList { screens, windows }
}
