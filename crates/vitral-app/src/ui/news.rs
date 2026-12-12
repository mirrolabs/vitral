// SPDX-License-Identifier: AGPL-3.0-only
//! The news of sharing, each in one short line under the devices: where the
//! sound went ("Sound on Android · Chrome"), for a few seconds; and the
//! lines that stay while they hold, such as a problem. A device that
//! connects or leaves is not news here: its row in the list above already
//! shows it, with its dot and its "USB" tag.

use eframe::egui::{self, Align, Color32, Rect, Response, Sense, Ui, Vec2};

use crate::events::SoundAt;
use crate::share::Sharing;
use crate::texts::Texts;
use crate::theme;
use crate::ui::{align, blocks, icons};

/// How long a piece of news shows, and how long it takes to fade, in
/// seconds.
const SHOWN_FOR: f64 = 6.0;
const FADE: f64 = 0.5;
/// The height of a line, and where its words start, after its mark.
pub const LINE: f32 = 24.0;
pub const TEXT_AT: f32 = 20.0;

/// What the news says, as far as it is told: the device the sound is on,
/// and whether it plays there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    sound: Option<(String, bool)>,
}

impl Seen {
    pub fn of(sharing: &Sharing) -> Self {
        let name = |id: &str| {
            sharing
                .devices
                .iter()
                .find(|d| d.id.as_deref() == Some(id))
                .map(|d| d.name.clone())
        };
        let sound = match &sharing.sound_at {
            SoundAt::Plays(id) => name(id).map(|n| (n, true)),
            SoundAt::Muted(id) => name(id).map(|n| (n, false)),
            SoundAt::Nowhere => None,
        };
        Self { sound }
    }
}

/// What a piece of news is about, which gives its mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Sound,
}

/// A piece of news.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub kind: Kind,
    pub text: String,
}

/// The news between two looks: the sound that moved.
fn news(before: &Seen, now: &Seen, texts: &Texts) -> Option<Item> {
    let say = |kind, words: &str, name: &str| Item {
        kind,
        text: words.replace("{device}", name),
    };
    if now.sound != before.sound {
        if let Some((name, plays)) = &now.sound {
            let words = if *plays {
                texts.sound_moved
            } else {
                texts.sound_muted_on
            };
            return Some(say(Kind::Sound, words, name));
        }
    }
    None
}

/// The latest news, and when it came.
#[derive(Clone, Default)]
pub struct News {
    seen: Option<Seen>,
    latest: Option<(Item, f64)>,
}

impl News {
    /// Looks at `now`, at `time`: what changed since the last look is the
    /// latest news. The first look tells nothing.
    pub fn look(&mut self, now: Seen, texts: &Texts, time: f64) {
        if let Some(before) = &self.seen {
            if let Some(item) = news(before, &now, texts) {
                self.latest = Some((item, time));
            }
        }
        self.seen = Some(now);
    }

    /// The news to show at `time`, and how opaque, as it fades.
    pub fn shown(&self, time: f64) -> Option<(&Item, f32)> {
        let (item, at) = self.latest.as_ref()?;
        let age = time - at;
        let opacity = ((SHOWN_FOR - age) / FADE).clamp(0.0, 1.0) as f32;
        (opacity > 0.0).then_some((item, opacity))
    }
}

/// The mark at the start of a line.
#[derive(Clone, Copy)]
pub enum Mark {
    /// A square dot, of a colour.
    Dot(Color32),
    /// The small speaker.
    Sound,
}

impl Kind {
    pub fn mark(self) -> Mark {
        match self {
            Kind::Sound => Mark::Sound,
        }
    }
}

/// A line: its mark, then `text`, white where `strong`, faded by
/// `opacity`; after it, a small button that says `action`, if any.
/// Returns the response of its words, for a hover that says more, and
/// whether the button was clicked.
pub fn line(
    ui: &mut Ui,
    (mark, text): (Mark, &str),
    strong: bool,
    opacity: f32,
    action: Option<&str>,
) -> (Response, bool) {
    let width = ui.available_width();
    // A line with a button is as tall as the button.
    let height = if action.is_some() {
        crate::ui::widgets::SEGMENT_HEIGHT
    } else {
        LINE
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let mut painter = ui.painter().clone();
    painter.multiply_opacity(opacity);
    let middle = rect.center().y.round();
    // The mark's left edge on the line's, as the section label's block.
    let at = egui::pos2(rect.left(), middle);
    match mark {
        Mark::Dot(color) => {
            painter.rect_filled(dot(at + Vec2::new(4.0, 0.0)), 0.0, color);
        }
        Mark::Sound => blocks::from_left(&painter, &icons::SPEAKER, at, 1.0, theme::WHITE),
    }
    let color = if strong { theme::WHITE } else { theme::DIM };
    let words = align::text(
        &painter,
        egui::pos2(rect.left() + TEXT_AT, middle),
        Align::Min,
        text,
        theme::text(13.0),
        color,
    );
    let response = ui.interact(words, ui.make_persistent_id(("news", text)), Sense::hover());
    let clicked = action.is_some_and(|action| {
        let left = egui::pos2(words.right() + 12.0, middle);
        super::choices::action(ui, left, response.id.with("action"), action)
    });
    (response, clicked)
}

/// An 8-point square dot centred on `at`, on whole points.
pub fn dot(at: egui::Pos2) -> Rect {
    Rect::from_center_size(egui::pos2(at.x.round(), at.y.round()), Vec2::splat(8.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Language;

    fn seen(sound: Option<(&str, bool)>) -> Seen {
        Seen {
            sound: sound.map(|(n, p)| (n.to_owned(), p)),
        }
    }

    #[test]
    fn the_sound_that_moves_is_news() {
        let texts = Language::En.texts();
        let before = seen(Some(("iPad", true)));
        let now = seen(Some(("Pixel", true)));
        assert_eq!(news(&before, &now, texts).unwrap().text, "Sound on Pixel");
        assert_eq!(news(&now, &now.clone(), texts), None);
        let muted = seen(Some(("Pixel", false)));
        assert_eq!(
            news(&now, &muted, texts).unwrap().text,
            "Sound muted on Pixel"
        );
    }

    #[test]
    fn news_shows_for_a_while_then_fades() {
        let texts = Language::En.texts();
        let mut news = News::default();
        // The first look is how things are, not news.
        news.look(seen(Some(("iPad", true))), texts, 0.0);
        assert!(news.shown(0.0).is_none());
        news.look(seen(Some(("Pixel", true))), texts, 10.0);
        let (item, opacity) = news.shown(11.0).expect("shown");
        assert_eq!((item.text.as_str(), opacity), ("Sound on Pixel", 1.0));
        let (_, fading) = news.shown(10.0 + SHOWN_FOR - FADE / 2.0).expect("fading");
        assert!(fading > 0.0 && fading < 1.0);
        assert!(news.shown(10.0 + SHOWN_FOR).is_none());
    }

    #[test]
    fn every_language_names_the_device_in_its_news() {
        for language in Language::ALL {
            let t = language.texts();
            for words in [
                t.notice_connected,
                t.notice_left,
                t.sound_moved,
                t.sound_muted_on,
            ] {
                assert!(words.contains("{device}"), "{language:?}: {words}");
            }
        }
    }
}
