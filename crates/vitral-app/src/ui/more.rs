// SPDX-License-Identifier: AGPL-3.0-only
//! A part of a screen that scrolls where it does not fit the window, with
//! no bar and no sign: what opens below the window scrolls into sight by
//! itself (the advanced options, [`super::advanced`]), and the wheel or a
//! finger scrolls the rest.

use eframe::egui::scroll_area::ScrollBarVisibility;
use eframe::egui::{ScrollArea, Ui};

/// Shows `add` in a part that scrolls, `salt` naming its place.
pub fn area<R>(ui: &mut Ui, salt: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ScrollArea::vertical()
        .id_salt(salt)
        .auto_shrink([false, false])
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .show(ui, add)
        .inner
}
