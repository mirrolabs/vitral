// SPDX-License-Identifier: AGPL-3.0-only
//! The sender's windows and screens, as the page's menu shows them
//! (`www/windows.js`, `www/screen-mode.js`): the link side turns
//! `WindowList`, `ScreenOptions` and `TextFocus` (spec section 5.21) into
//! the shapes of the menu's hooks, and posts them to the page
//! ([`bridge::WINDOW_LIST`], [`bridge::SCREEN_OPTIONS`],
//! [`bridge::TEXT_FOCUS`]), which calls the hooks ([`crate::page`]).
//!
//! Screens are named by their index in the list, which is what a request
//! names them by. A screen made for a device is called by that device's
//! name, the others by the sender's name for them. The screens the menu
//! offers to mirror are those of the last list: a list whose screens
//! changed posts the last options again, with them.

use std::cell::RefCell;

use js_sys::{Array, Object, Reflect};
use vitral_proto::{screen_flags, screen_mode, ListedScreen, NO_SCREEN};

use super::*;
use crate::screens::{called, same_screens};

/// The fields of a `ScreenOptions`: mode, screen, width, height, scale and
/// flags.
type Options = (u8, u8, u32, u32, u16, u8);

thread_local! {
    /// The screens of the last list, which `ScreenOptions` refers to.
    static SCREENS: RefCell<Vec<ListedScreen>> = const { RefCell::new(Vec::new()) };
    /// The last `ScreenOptions` of this session.
    static OPTIONS: RefCell<Option<Options>> = const { RefCell::new(None) };
}

/// An object of `fields`, for a hook.
fn object(fields: &[(&str, JsValue)]) -> JsValue {
    let o = Object::new();
    for (key, value) in fields {
        let _ = Reflect::set(&o, &(*key).into(), value);
    }
    o.into()
}

/// A screen index for the menu, or null.
fn index(screen: u8) -> JsValue {
    match screen {
        NO_SCREEN => JsValue::NULL,
        i => i.into(),
    }
}

impl Connection {
    /// A new session: the list and options it had are no longer the
    /// sender's.
    pub(super) fn windows_reset(&mut self) {
        SCREENS.with(|s| s.borrow_mut().clear());
        OPTIONS.with(|o| *o.borrow_mut() = None);
    }

    /// Posts the page a `WindowList`, `ScreenOptions` or `TextFocus` event.
    pub(super) fn windows_event(&mut self, event: Event) {
        match event {
            Event::WindowList { screens, windows } => {
                // [{ id, title, screen, app, minimized, elevated }]
                let listed: Array = windows
                    .iter()
                    .map(|w| {
                        object(&[
                            ("id", w.id.into()),
                            ("title", w.title.as_str().into()),
                            ("screen", index(w.screen)),
                            ("app", w.app.as_str().into()),
                            ("minimized", w.minimized.into()),
                            ("elevated", w.elevated.into()),
                        ])
                    })
                    .collect();
                // [{ id, name, here, primary, own }]
                let shown: Array = screens
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        object(&[
                            ("id", (i as u32).into()),
                            ("name", called(s).into()),
                            ("here", s.here.into()),
                            ("primary", s.primary.into()),
                            ("own", s.own.into()),
                        ])
                    })
                    .collect();
                let here = screens.iter().position(|s| s.here).map(|i| i as u32);
                let here = here.map_or(JsValue::NULL, JsValue::from);
                let changed = SCREENS.with(|s| {
                    let mut known = s.borrow_mut();
                    let changed = !same_screens(&known, &screens);
                    *known = screens;
                    changed
                });
                self.post(
                    bridge::WINDOW_LIST,
                    &[listed.into(), shown.into(), here],
                    None,
                );
                // The menu offers the screens of this list from now on.
                if let Some(options) = OPTIONS.with(|o| *o.borrow()).filter(|_| changed) {
                    self.post_options(options);
                }
            }
            Event::ScreenOptions {
                mode,
                screen,
                width,
                height,
                scale,
                flags,
            } => {
                let options = (mode, screen, width, height, scale, flags);
                OPTIONS.with(|o| *o.borrow_mut() = Some(options));
                self.post_options(options);
            }
            Event::TextFocus { focused } => {
                self.post(bridge::TEXT_FOCUS, &[focused.into()], None);
            }
            _ => {}
        }
    }

    /// Posts the page `options`, with the screens of the last list.
    fn post_options(&mut self, (mode, screen, width, height, scale, flags): Options) {
        let extends = mode == screen_mode::EXTEND;
        // [{ index, name, primary, isThisDevice }]
        let screens: Array = SCREENS.with(|s| {
            s.borrow()
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    object(&[
                        ("index", (i as u32).into()),
                        ("name", called(s).into()),
                        ("primary", s.primary.into()),
                        ("isThisDevice", (s.here && extends).into()),
                    ])
                })
                .collect()
        });
        let scale = match scale {
            0 => JsValue::from("auto"),
            percent => percent.into(),
        };
        let on = |flag: u8| JsValue::from(flags & flag != 0);
        let mirrored = match extends {
            true => JsValue::NULL,
            false => index(screen),
        };
        let options = object(&[
            ("mode", if extends { "extend" } else { "mirror" }.into()),
            ("mirrorOf", mirrored),
            ("scale", scale),
            ("primary", on(screen_flags::PRIMARY)),
            ("screens", screens.into()),
            ("width", width.into()),
            ("height", height.into()),
            ("canScale", on(screen_flags::CAN_SCALE)),
            ("canPrimary", on(screen_flags::CAN_PRIMARY)),
            ("integerScale", on(screen_flags::INTEGER_SCALE)),
        ]);
        self.post(bridge::SCREEN_OPTIONS, &[options], None);
    }
}
