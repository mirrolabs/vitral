// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of the window list's messages on the wire (section 5.21).

use super::super::*;
use crate::{
    caps, screen_flags, screen_mode, screen_request, window_request, ListedScreen, ListedWindow,
    Message, MAX_LISTED_SCREENS, MAX_WINDOWS, MAX_WINDOW_NAME, MAX_WINDOW_TITLE, NO_SCREEN,
};

fn screen(name: &str, here: bool) -> ListedScreen {
    ListedScreen {
        name: name.into(),
        shown_on: if here {
            "iPad · Safari".into()
        } else {
            "".into()
        },
        here,
        primary: !here,
        own: here,
    }
}

fn window(id: u32, title: &str, screen: u8) -> ListedWindow {
    ListedWindow {
        id,
        title: title.into(),
        app: "firefox".into(),
        screen,
        minimized: id % 2 == 0,
        elevated: id % 3 == 0,
    }
}

fn list(screens: Vec<ListedScreen>, windows: Vec<ListedWindow>) -> Message {
    Message::WindowList { screens, windows }
}

#[test]
fn the_window_messages_round_trip() {
    let two = list(
        vec![screen("DELL U2720Q", false), screen("Meta-1", true)],
        vec![
            window(7, "Report — Writer", 0),
            window(8, "Ñandú", 1),
            window(9, "", NO_SCREEN),
        ],
    );
    assert_eq!(decode(&encode(&two)), Ok(two));
    assert_eq!(
        decode(&encode(&list(vec![], vec![]))),
        Ok(list(vec![], vec![]))
    );
    // Type, two counts: three bytes for an empty list.
    assert_eq!(encode(&list(vec![], vec![])).len(), 3);
    let most = list(
        (0..MAX_LISTED_SCREENS)
            .map(|_| screen(&"s".repeat(64), false))
            .collect(),
        (0..MAX_WINDOWS as u32)
            .map(|id| window(id, &"t".repeat(MAX_WINDOW_TITLE), 15))
            .collect(),
    );
    let bytes = encode(&most);
    assert!(bytes.len() < 16 * 1024, "{} bytes at most", bytes.len());
    assert_eq!(decode(&bytes), Ok(most));
    for msg in [
        Message::WindowRequest {
            action: window_request::LIST,
            id: 0,
            screen: 0,
        },
        Message::WindowRequest {
            action: window_request::BRING,
            id: u32::MAX,
            screen: 0,
        },
        Message::WindowRequest {
            action: window_request::MOVE,
            id: 3,
            screen: 15,
        },
        Message::TextFocus { focused: true },
        Message::TextFocus { focused: false },
        Message::ScreenOptions {
            mode: screen_mode::EXTEND,
            screen: 1,
            width: 2048,
            height: 1536,
            scale: 0,
            flags: screen_flags::ALL,
        },
        Message::ScreenOptions {
            mode: screen_mode::MIRROR,
            screen: NO_SCREEN,
            width: 0,
            height: 0,
            scale: 175,
            flags: 0,
        },
        Message::ScreenRequest {
            action: screen_request::MIRROR,
            value: 15,
        },
        Message::ScreenRequest {
            action: screen_request::SCALE,
            value: 125,
        },
        Message::ScreenRequest {
            action: screen_request::PRIMARY,
            value: 1,
        },
    ] {
        assert!(msg.is_windows());
        assert_eq!(decode(&encode(&msg)), Ok(msg));
    }
    assert_eq!(caps::MORE, 1 << 31);
    assert_eq!(caps::names(caps::MORE), ["more"]);
    assert_eq!(caps::more::WINDOWS, 1 << 0);
    assert_eq!(caps::more::names(caps::more::WINDOWS), ["windows"]);
    assert_eq!(caps::more::WINDOWS_AFTER_LOGIN, 1 << 2);
    assert_eq!(
        caps::more::names(caps::more::WINDOWS_AFTER_LOGIN),
        ["windows-after-login"]
    );
    // The second word, both ways; bits of a later version travel as they
    // are, and are left out when negotiated.
    for caps in [caps::more::WINDOWS, 0, u32::MAX] {
        let features = Message::Features { caps };
        assert_eq!(decode(&encode(&features)), Ok(features));
    }
    assert_eq!(encode(&Message::Features { caps: 1 }), [0x08, 1, 0, 0, 0]);
    assert_eq!(caps::more::negotiate(u32::MAX, u32::MAX), caps::more::ALL);
    assert_eq!(caps::more::negotiate(caps::more::WINDOWS, 0), 0);
}

#[test]
fn long_lists_and_texts_are_cut_to_their_bounds() {
    let long = list(
        vec![screen(&"é".repeat(40), true)],
        (0..=MAX_WINDOWS as u32 + 3)
            .map(|id| window(id, &"ü".repeat(100), 0))
            .collect(),
    );
    let Ok(Message::WindowList { screens, windows }) = decode(&encode(&long)) else {
        panic!("a long list is cut, not refused");
    };
    assert_eq!(windows.len(), MAX_WINDOWS);
    assert_eq!(screens[0].name.len(), MAX_WINDOW_NAME);
    // 128 bytes of two-byte characters: 64 of them, cut between two.
    assert_eq!(windows[0].title, "ü".repeat(64));
}

#[test]
fn window_messages_out_of_bounds_are_refused() {
    let refused = |msg: Message| decode(&encode(&msg)).is_err();
    assert!(refused(list(
        vec![screen("a", false)],
        vec![window(1, "x", 1)]
    )));
    assert!(refused(list(
        vec![screen("a", true), screen("b", true)],
        vec![]
    )));
    assert!(refused(list(
        vec![screen("a", false)],
        vec![window(1, "x", 0), window(1, "y", 0)]
    )));
    assert!(refused(list(vec![], vec![window(1, "a\tb", NO_SCREEN)])));
    assert!(refused(Message::WindowRequest {
        action: window_request::LAST + 1,
        id: 1,
        screen: 0,
    }));
    assert!(refused(Message::WindowRequest {
        action: window_request::MOVE,
        id: 1,
        screen: MAX_LISTED_SCREENS as u8,
    }));
    // Bytes no encoder writes: counts past the bounds, unknown flags, a
    // boolean other than 0 or 1, text that is not UTF-8.
    let raw = |bytes: &[u8]| decode(bytes).is_err();
    assert!(raw(&[0x70, 17, 0]), "seventeen screens");
    assert!(raw(&[0x70, 0, 65]), "sixty-five windows");
    assert!(raw(&[0x70, 1, 16, 0, 0, 0]), "a screen flag unknown");
    assert!(
        raw(&[0x70, 0, 1, 1, 0, 0, 0, 0xff, 4, 0, 0]),
        "a window flag"
    );
    assert!(raw(&[0x70, 1, 0, 1, 0xff, 0, 0]), "a name not UTF-8");
    assert!(raw(&[0x72, 2]), "a focus neither on nor off");
    assert!(
        raw(&[0x70, 1, 8, 0, 0, 0]),
        "a screen flag past the own one"
    );
    let options = |mode: u8, screen: u8, size: u32, scale: u16, flags: u8| {
        refused(Message::ScreenOptions {
            mode,
            screen,
            width: size,
            height: size,
            scale,
            flags,
        })
    };
    assert!(!options(1, 3, 800, 150, 1), "valid");
    assert!(options(2, 3, 800, 150, 1), "a mode unknown");
    assert!(options(1, 16, 800, 150, 1), "a screen past the most");
    assert!(options(1, 3, 16_385, 150, 1), "too large");
    assert!(options(1, 3, 800, 20, 1), "a scale out of bounds");
    assert!(
        !options(1, 3, 800, 150, screen_flags::INTEGER_SCALE),
        "integer scale"
    );
    assert!(
        options(1, 3, 800, 150, screen_flags::ALL + 1),
        "a flag unknown"
    );
    let request = |action, value| refused(Message::ScreenRequest { action, value });
    assert!(request(screen_request::EXTEND, 1));
    assert!(request(screen_request::MIRROR, 16));
    assert!(request(screen_request::SCALE, 130), "not a scale offered");
    assert!(!request(screen_request::SCALE, 0), "the sender's choice");
    assert!(request(screen_request::PRIMARY, 2));
    assert!(request(screen_request::LAST + 1, 0));
    assert!(raw(&[0x70, 0, 0, 0]), "a byte past the list");
}
