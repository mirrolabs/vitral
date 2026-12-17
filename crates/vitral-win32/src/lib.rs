// SPDX-License-Identifier: AGPL-3.0-only
//! The calls to Windows that Vitral needs and no safe library offers.
//!
//! This is the only crate of the workspace allowed unsafe code, and only in
//! the modules that call the system, which are compiled on Windows only:
//! `adapter`, `admin_folder`, `buttons`, `capture_access`, `caret`, `cursor`,
//! `devices`, `display`, `display_driver`, `message`, `notify`, `pen`, `pointer`, `power`,
//! `primary`, `pro_audio`, `settings`, `text_focus`, `timer`, `top_windows`,
//! `touch`, `video` and `windows`. Each unsafe block holds one call and a
//! `SAFETY:` comment.
//!
//! Everything that can be done without the system is safe code, compiled and
//! tested on every platform. Examples: a cursor's bitmaps turned into a
//! picture ([`shape`]), a picture turned into an encoder's input ([`nv12`]),
//! an encoder's output read back ([`coded`]), a decoded picture made ready to
//! show ([`decoded`]), which graphics card draws the virtual displays
//! ([`render_card`]), the windows the system lists ([`top_window`]),
//! which windows a device may bring and where they go ([`window_place`]),
//! and whether the focused element takes typed text ([`text_field`]).
//! `vitral-windows`, `vitral-video`, `vitral-audio` and `vitral-app` call this
//! crate.

pub mod coded;
pub mod decoded;
pub mod display_protocol;
pub mod encoder_turn;
pub mod nv12;
pub mod render_card;
pub mod scale_steps;
pub mod shape;
pub mod text_field;
pub mod top_window;
pub mod window_place;

#[cfg(windows)]
#[allow(unsafe_code)]
pub mod adapter;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod admin_folder;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod buttons;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod capture_access;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod caret;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod cursor;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod devices;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod display;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod display_driver;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod message;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod notify;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod pen;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod pointer;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod power;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod primary;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod pro_audio;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod scale;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod settings;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod taskbar;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod text_focus;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod timer;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod top_windows;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod touch;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod video;
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod windows;
