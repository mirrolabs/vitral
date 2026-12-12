// SPDX-License-Identifier: AGPL-3.0-only
//! Bytes of the window list messages (spec §5.21): `WindowList`,
//! `WindowRequest`, `TextFocus`, `ScreenOptions` and `ScreenRequest`.

use super::{ty, DecodeError, In, Out};
use crate::{
    screen_flags, screen_mode, valid_screen_request, valid_window_list, valid_window_text,
    window_request, ListedScreen, ListedWindow, Message, MAX_LISTED_SCREENS, MAX_WINDOWS,
    MAX_WINDOW_NAME, MAX_WINDOW_TITLE, NO_SCREEN,
};

/// Flag of a listed screen: [`ListedScreen::here`].
const HERE: u8 = 1;
/// Flag of a listed screen: [`ListedScreen::primary`].
const PRIMARY: u8 = 2;
/// Flag of a listed screen: [`ListedScreen::own`].
const OWN: u8 = 4;
/// Flag of a listed window: [`ListedWindow::minimized`].
const MINIMIZED: u8 = 1;
/// Flag of a listed window: [`ListedWindow::elevated`].
const ELEVATED: u8 = 2;

/// Writes `msg` if it belongs to this group; returns false otherwise.
pub(super) fn encode(o: &mut Out, msg: &Message) -> bool {
    match msg {
        Message::WindowList { screens, windows } => {
            o.u8(ty::WINDOW_LIST);
            // Lists longer than their bounds are cut, so the counts and the
            // entries agree; the receiver refuses them whole otherwise.
            let screens = &screens[..screens.len().min(MAX_LISTED_SCREENS)];
            o.u8(screens.len() as u8);
            for s in screens {
                let flag = |on: bool, bit: u8| if on { bit } else { 0 };
                o.u8(flag(s.here, HERE) | flag(s.primary, PRIMARY) | flag(s.own, OWN));
                o.text_u8(&s.name, MAX_WINDOW_NAME);
                o.text_u8(&s.shown_on, MAX_WINDOW_NAME);
            }
            let windows = &windows[..windows.len().min(MAX_WINDOWS)];
            o.u8(windows.len() as u8);
            for w in windows {
                o.u32(w.id);
                o.u8(w.screen);
                let flags = (if w.minimized { MINIMIZED } else { 0 })
                    | (if w.elevated { ELEVATED } else { 0 });
                o.u8(flags);
                o.text_u8(&w.title, MAX_WINDOW_TITLE);
                o.text_u8(&w.app, MAX_WINDOW_NAME);
            }
        }
        Message::WindowRequest { action, id, screen } => {
            o.u8(ty::WINDOW_REQUEST);
            o.u8(*action);
            o.u32(*id);
            o.u8(*screen);
        }
        Message::TextFocus { focused } => {
            o.u8(ty::TEXT_FOCUS);
            o.bool(*focused);
        }
        Message::ScreenOptions {
            mode,
            screen,
            width,
            height,
            scale,
            flags,
        } => {
            o.u8(ty::SCREEN_OPTIONS);
            o.u8(*mode);
            o.u8(*screen);
            o.u32(*width);
            o.u32(*height);
            o.u16(*scale);
            o.u8(*flags);
        }
        Message::ScreenRequest { action, value } => {
            o.u8(ty::SCREEN_REQUEST);
            o.u8(*action);
            o.u16(*value);
        }
        _ => return false,
    }
    true
}

/// Reads a message of type `kind` after its type byte, if it belongs to
/// this group; `Ok(None)` otherwise.
pub(super) fn decode(kind: u8, i: &mut In<'_>) -> Result<Option<Message>, DecodeError> {
    Ok(Some(match kind {
        ty::WINDOW_LIST => decode_list(i)?,
        ty::WINDOW_REQUEST => decode_request(i)?,
        ty::TEXT_FOCUS => Message::TextFocus { focused: i.bool()? },
        ty::SCREEN_OPTIONS => decode_options(i)?,
        ty::SCREEN_REQUEST => decode_screen_request(i)?,
        _ => return Ok(None),
    }))
}

/// Reads a `WindowList` after its type.
fn decode_list(i: &mut In<'_>) -> Result<Message, DecodeError> {
    let count = usize::from(i.u8()?);
    if count > MAX_LISTED_SCREENS {
        return Err(DecodeError::Invalid("window list screen count"));
    }
    let screens = (0..count)
        .map(|_| {
            let flags = i.u8()?;
            if flags & !(HERE | PRIMARY | OWN) != 0 {
                return Err(DecodeError::Invalid("window list screen flags"));
            }
            Ok(ListedScreen {
                name: read_text(i, MAX_WINDOW_NAME)?,
                shown_on: read_text(i, MAX_WINDOW_NAME)?,
                here: flags & HERE != 0,
                primary: flags & PRIMARY != 0,
                own: flags & OWN != 0,
            })
        })
        .collect::<Result<Vec<_>, DecodeError>>()?;
    let count = usize::from(i.u8()?);
    if count > MAX_WINDOWS {
        return Err(DecodeError::Invalid("window count"));
    }
    let windows = (0..count)
        .map(|_| {
            let id = i.u32()?;
            let screen = i.u8()?;
            let flags = i.u8()?;
            if flags & !(MINIMIZED | ELEVATED) != 0 {
                return Err(DecodeError::Invalid("window flags"));
            }
            Ok(ListedWindow {
                id,
                title: read_text(i, MAX_WINDOW_TITLE)?,
                app: read_text(i, MAX_WINDOW_NAME)?,
                screen,
                minimized: flags & MINIMIZED != 0,
                elevated: flags & ELEVATED != 0,
            })
        })
        .collect::<Result<Vec<_>, DecodeError>>()?;
    if !valid_window_list(&screens, &windows) {
        return Err(DecodeError::Invalid("window list"));
    }
    Ok(Message::WindowList { screens, windows })
}

/// Reads a `WindowRequest` after its type.
fn decode_request(i: &mut In<'_>) -> Result<Message, DecodeError> {
    let action = i.u8()?;
    if action > window_request::LAST {
        return Err(DecodeError::Invalid("unknown window request"));
    }
    let id = i.u32()?;
    let screen = i.u8()?;
    if usize::from(screen) >= MAX_LISTED_SCREENS {
        return Err(DecodeError::Invalid("window request screen"));
    }
    Ok(Message::WindowRequest { action, id, screen })
}

/// Reads a `ScreenOptions` after its type: a known mode, a screen of a list
/// or none, a size within bounds or 0, a scale of a screen or 0, and known
/// flags.
fn decode_options(i: &mut In<'_>) -> Result<Message, DecodeError> {
    let mode = i.u8()?;
    if mode > screen_mode::LAST {
        return Err(DecodeError::Invalid("unknown screen mode"));
    }
    let screen = i.u8()?;
    if screen != NO_SCREEN && usize::from(screen) >= MAX_LISTED_SCREENS {
        return Err(DecodeError::Invalid("screen options screen"));
    }
    let (width, height) = (i.u32()?, i.u32()?);
    if width > crate::MAX_DIMENSION || height > crate::MAX_DIMENSION {
        return Err(DecodeError::Invalid("screen options size"));
    }
    let scale = i.u16()?;
    if scale != 0 && !crate::SCREEN_SCALES.contains(&scale) {
        return Err(DecodeError::Invalid("screen options scale"));
    }
    let flags = i.u8()?;
    if flags & !screen_flags::ALL != 0 {
        return Err(DecodeError::Invalid("screen options flags"));
    }
    Ok(Message::ScreenOptions {
        mode,
        screen,
        width,
        height,
        scale,
        flags,
    })
}

/// Reads a `ScreenRequest` after its type ([`valid_screen_request`]).
fn decode_screen_request(i: &mut In<'_>) -> Result<Message, DecodeError> {
    let (action, value) = (i.u8()?, i.u16()?);
    if !valid_screen_request(action, value) {
        return Err(DecodeError::Invalid("screen request"));
    }
    Ok(Message::ScreenRequest { action, value })
}

/// Reads text of at most `max` bytes, its length first as a `u8`.
fn read_text(i: &mut In<'_>, max: usize) -> Result<String, DecodeError> {
    let len = usize::from(i.u8()?);
    i.text(len, "window list text", |t| valid_window_text(t, max))
}
