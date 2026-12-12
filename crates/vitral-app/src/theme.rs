// SPDX-License-Identifier: AGPL-3.0-only
//! The look: black, white and grey, square corners, Geist for text and
//! Geist Mono for labels and numbers, as on Vitral's website.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke,
    TextStyle,
};

use crate::texts::Language;

pub const BLACK: Color32 = Color32::from_rgb(0, 0, 0);
/// Cells, a shade above the background.
pub const CELL: Color32 = Color32::from_rgb(10, 10, 10);
pub const CELL_HOVER: Color32 = Color32::from_rgb(20, 20, 20);
/// Rules and cell borders.
pub const RULE: Color32 = Color32::from_rgb(38, 38, 38);
pub const WHITE: Color32 = Color32::from_rgb(245, 245, 245);
pub const DIM: Color32 = Color32::from_rgb(138, 138, 138);
pub const FAINT: Color32 = Color32::from_rgb(70, 70, 70);
/// Only for what is live: a device connected.
pub const OK: Color32 = Color32::from_rgb(52, 211, 120);
pub const WARN: Color32 = Color32::from_rgb(240, 180, 60);

/// The family of Geist Mono.
pub fn mono() -> FontFamily {
    FontFamily::Name("mono".into())
}

/// The family of Geist Medium, for headlines.
pub fn medium() -> FontFamily {
    FontFamily::Name("medium".into())
}

pub fn text(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn headline(size: f32) -> FontId {
    FontId::new(size, medium())
}

pub fn label(size: f32) -> FontId {
    FontId::new(size, mono())
}

/// Installs the fonts and the look.
pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts(None));
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, headline(28.0)),
            (TextStyle::Body, text(15.0)),
            (TextStyle::Button, text(15.0)),
            (TextStyle::Small, text(12.0)),
            (TextStyle::Monospace, label(13.0)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(10.0, 10.0);
        style.spacing.button_padding = egui::vec2(16.0, 10.0);
        style.spacing.window_margin = Margin::same(24);
        // A scroll bar as thin as a rule, over the content, seen only while
        // scrolling or near it.
        style.spacing.scroll = egui::style::ScrollStyle {
            bar_width: 6.0,
            floating_width: 2.0,
            floating_allocated_width: 0.0,
            foreground_color: false,
            dormant_background_opacity: 0.0,
            active_background_opacity: 0.0,
            interact_background_opacity: 0.0,
            dormant_handle_opacity: 0.0,
            active_handle_opacity: 0.35,
            interact_handle_opacity: 0.6,
            ..egui::style::ScrollStyle::floating()
        };
        let v = &mut style.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = BLACK;
        v.window_fill = CELL;
        v.extreme_bg_color = BLACK;
        v.faint_bg_color = CELL;
        v.window_stroke = Stroke::new(1.0, RULE);
        v.window_corner_radius = CornerRadius::ZERO;
        v.menu_corner_radius = CornerRadius::ZERO;
        v.selection.bg_fill = WHITE;
        v.selection.stroke = Stroke::new(1.0, BLACK);
        v.override_text_color = Some(WHITE);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::ZERO;
            w.bg_stroke = Stroke::new(1.0, RULE);
            w.fg_stroke = Stroke::new(1.0, WHITE);
        }
        v.widgets.inactive.bg_fill = CELL;
        v.widgets.inactive.weak_bg_fill = CELL;
        v.widgets.hovered.bg_fill = CELL_HOVER;
        v.widgets.hovered.weak_bg_fill = CELL_HOVER;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, DIM);
        v.widgets.active.bg_fill = WHITE;
        v.widgets.active.weak_bg_fill = WHITE;
        v.widgets.active.fg_stroke = Stroke::new(1.0, BLACK);
    });
}

/// Installs the fonts for `language`: Geist, and after it the system's font
/// for what Geist lacks, where the language needs one ([`crate::fonts`]).
pub fn speak(ctx: &egui::Context, language: Language) {
    ctx.set_fonts(fonts(crate::fonts::for_language(language)));
}

/// Geist in every family, then `fallback`, where given, for what it lacks.
fn fonts(fallback: Option<(String, FontData)>) -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    let add = |fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add(
        &mut fonts,
        "geist",
        include_bytes!("../assets/fonts/Geist-Regular.ttf"),
    );
    add(
        &mut fonts,
        "geist-medium",
        include_bytes!("../assets/fonts/Geist-Medium.ttf"),
    );
    add(
        &mut fonts,
        "geist-mono",
        include_bytes!("../assets/fonts/GeistMono-Regular.ttf"),
    );
    let families = [
        (FontFamily::Proportional, "geist"),
        (FontFamily::Monospace, "geist-mono"),
        (mono(), "geist-mono"),
        (medium(), "geist-medium"),
    ];
    let fallback = fallback.map(|(name, data)| {
        fonts.font_data.insert(name.clone(), Arc::new(data));
        name
    });
    for (family, font) in families {
        let chain = std::iter::once(font.to_owned()).chain(fallback.clone());
        fonts.families.insert(family, chain.collect());
    }
    fonts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fallback_follows_geist_in_every_family() {
        let geist = FontData::from_static(include_bytes!("../assets/fonts/Geist-Regular.ttf"));
        let fonts = fonts(Some(("system:other".to_owned(), geist)));
        assert_eq!(fonts.families.len(), 4);
        for chain in fonts.families.values() {
            assert_eq!(chain.len(), 2);
            assert_eq!(chain[1], "system:other");
        }
        assert!(fonts.font_data.contains_key("system:other"));
        let alone = super::fonts(None);
        assert!(alone.families.values().all(|chain| chain.len() == 1));
    }
}
