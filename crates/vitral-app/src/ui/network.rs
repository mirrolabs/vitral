// SPDX-License-Identifier: AGPL-3.0-only
//! Whether devices can reach this computer (Windows), under the QR code:
//! the application looks at Windows' firewall when sharing starts
//! ([`crate::network_check`]) and says what it saw. When devices are kept
//! out, a button lets them through, which Windows asks the user's
//! permission for; when it could not tell, the button is offered for a
//! device that does not connect.

use eframe::egui::{vec2, Align, Color32, Layout, RichText, Ui};

use crate::activation::Outcome;
use crate::texts::Texts;
use crate::theme;
use crate::ui::widgets;

/// Where letting devices through the firewall stands.
#[derive(Debug, Clone, Copy)]
pub struct State {
    pub running: bool,
    pub done: Option<Outcome>,
    /// Whether the firewall lets devices reach the sender; `None` until
    /// seen, or when it could not be told.
    pub allowed: Option<bool>,
    /// A network the computer is on is marked public: what keeps devices
    /// out, when they are kept out.
    pub public: bool,
}

/// What to say, how, and whether to offer the button.
fn said(texts: &Texts, state: State) -> (&'static str, Color32, bool) {
    if state.running {
        return (texts.network_checking, theme::DIM, false);
    }
    match (state.allowed, state.public, state.done) {
        (_, _, Some(Outcome::Failed)) => (texts.network_failed, theme::DIM, true),
        // Let through, and not looked at again yet.
        (None, _, Some(_)) => (texts.network_done, theme::DIM, false),
        (Some(true), _, _) => (texts.network_ready, theme::DIM, false),
        // The button lets devices in on the public network too.
        (Some(false), true, _) => (texts.network_public, theme::WHITE, true),
        (Some(false), false, _) => (texts.network_missing, theme::WHITE, true),
        (None, _, _) => (texts.network_help, theme::FAINT, true),
    }
}

/// Draws what is known; true when the user asks to let devices through.
pub fn help(ui: &mut Ui, texts: &Texts, state: State) -> bool {
    let (text, color, offered) = said(texts, state);
    let button = if state.allowed == Some(false) {
        texts.network_grant
    } else {
        texts.network_fix
    };
    let mut asked = false;
    // The row is as tall as the button, so that the words sit at its
    // middle.
    let row = vec2(ui.available_width(), widgets::BUTTON_HEIGHT);
    let layout = Layout::left_to_right(Align::Center).with_main_wrap(true);
    ui.allocate_ui_with_layout(row, layout, |ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.label(RichText::new(text).font(theme::label(11.0)).color(color));
        if offered {
            asked = widgets::secondary(ui, button).clicked();
        }
    });
    asked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(allowed: Option<bool>, public: bool) -> State {
        State {
            running: false,
            done: None,
            allowed,
            public,
        }
    }

    #[test]
    fn the_button_shows_only_when_it_may_help() {
        let texts = crate::texts::Language::Es.texts();
        let (text, _, offered) = said(texts, state(Some(true), false));
        assert_eq!((text, offered), (texts.network_ready, false));
        let (text, _, offered) = said(texts, state(Some(false), false));
        assert_eq!((text, offered), (texts.network_missing, true));
        let (text, _, offered) = said(texts, state(Some(true), true));
        assert_eq!((text, offered), (texts.network_ready, false));
        let (text, _, offered) = said(texts, state(Some(false), true));
        assert_eq!((text, offered), (texts.network_public, true));
        let (text, _, offered) = said(texts, state(None, false));
        assert_eq!((text, offered), (texts.network_help, true));
    }
}
