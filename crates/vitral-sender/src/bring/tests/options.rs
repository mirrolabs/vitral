// SPDX-License-Identifier: AGPL-3.0-only
//! How a device is told it shows the desktop, and what it asks for itself
//! becoming the application's commands, over a desktop of plain values: a
//! tablet that extends the desktop onto HEADLESS-1, and a television that
//! mirrors DP-1.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::Instant;

use vitral_proto::{screen_flags, screen_mode, screen_request, Message, NO_SCREEN};

use super::{tablet, window, Fake};
use crate::bring::{Desk, Desktop, Here, Monitor, Sent, Viewer, Window};

thread_local! {
    /// The commands the desk gave the program, on this test's thread.
    static ORDERED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn ordered() -> Vec<String> {
    ORDERED.with(|o| o.take())
}

/// The fake desktop, where the program scales devices' screens and makes
/// them the main display, if `offers`.
struct Offering(Arc<Fake>, bool);

impl Desktop for Offering {
    fn monitors(&self) -> crate::Result<Vec<Monitor>> {
        self.0.monitors()
    }
    fn windows(&self) -> crate::Result<Vec<Window>> {
        self.0.windows()
    }
    fn bring(&self, key: u64, monitor: &str) -> crate::Result<()> {
        self.0.bring(key, monitor)
    }
    fn can_scale(&self) -> bool {
        self.1
    }
    fn can_make_primary(&self) -> bool {
        self.1
    }
}

/// The tablet's screen and the television's, of one desk.
fn screens(offers: bool) -> (Here, Here) {
    let fake = Arc::new(Fake::default());
    *fake.windows.lock().unwrap() = vec![window(0xa1, "Editor", "DP-1")];
    let desk = Desk::new("test", Box::new(Offering(fake, offers)));
    let desk = desk.ordering(|command| ORDERED.with(|o| o.borrow_mut().push(command.into())));
    let on = |monitor: &'static str| Here {
        desk: Arc::clone(&desk),
        monitor: Arc::new(move || Some(monitor.into())),
    };
    (on("HEADLESS-1"), on("DP-1"))
}

fn television() -> Viewer<'static> {
    Viewer {
        device: "tv",
        name: "Television",
        extends: false,
        size: Some((1920, 1080)),
        integer_scale: true,
    }
}

/// A `ScreenOptions`: mode, screen, size, scale and flags.
type Options = (u8, u8, (u32, u32), u16, u8);

fn options(msgs: &[Message]) -> Option<Options> {
    msgs.iter().find_map(|m| match *m {
        Message::ScreenOptions {
            mode,
            screen,
            width,
            height,
            scale,
            flags,
        } => Some((mode, screen, (width, height), scale, flags)),
        _ => None,
    })
}

/// Both devices told the list once the desk looked.
fn told(tab: &Here, tv: &Here) -> (Sent, Sent) {
    let (mut sent_tab, mut sent_tv) = (Sent::default(), Sent::default());
    tab.news(&mut sent_tab, tablet());
    tv.news(&mut sent_tv, television());
    tab.desk.look(Instant::now());
    tab.news(&mut sent_tab, tablet());
    tv.news(&mut sent_tv, television());
    (sent_tab, sent_tv)
}

#[test]
fn each_device_is_told_how_it_shows_the_desktop() {
    let (tab, tv) = screens(true);
    let (mut sent_tab, mut sent_tv) = (Sent::default(), Sent::default());
    tab.news(&mut sent_tab, tablet());
    tv.news(&mut sent_tv, television());
    tab.desk.look(Instant::now());
    let offered = screen_flags::CAN_SCALE | screen_flags::CAN_PRIMARY;
    let for_tablet = tab.news(&mut sent_tab, tablet());
    assert_eq!(
        options(&for_tablet),
        Some((screen_mode::EXTEND, 1, (2048, 1536), 0, offered))
    );
    // The list says which screen is the main one and which a device's own.
    let Some(Message::WindowList { screens, .. }) = for_tablet.first() else {
        panic!("the list first");
    };
    let flags: Vec<_> = screens.iter().map(|s| (s.primary, s.own, s.here)).collect();
    assert_eq!(flags, [(true, false, false), (false, true, true)]);
    // Mirroring: the mirrored screen, at its own size; nothing to choose.
    assert_eq!(
        options(&tv.news(&mut sent_tv, television())),
        Some((screen_mode::MIRROR, 0, (1920, 1080), 0, 0))
    );
    // What the application chose for the tablet is told to it.
    tab.desk.chose_scale("dev", Some(175));
    tab.desk.chose_primary("dev", true);
    tab.desk.look(Instant::now());
    let flags = offered | screen_flags::PRIMARY;
    assert_eq!(
        options(&tab.news(&mut sent_tab, tablet())),
        Some((screen_mode::EXTEND, 1, (2048, 1536), 175, flags))
    );
    assert_eq!(
        options(&tv.news(&mut sent_tv, television())),
        None,
        "unchanged"
    );
}

#[test]
fn what_a_device_asks_for_itself_becomes_the_application_s_command() {
    let (tab, tv) = screens(true);
    let (mut sent_tab, mut sent_tv) = told(&tab, &tv);
    let ask = |here: &Here, sent: &mut Sent, viewer, action, value| {
        sent.asked.push(Message::ScreenRequest { action, value });
        here.news(sent, viewer);
        ordered()
    };
    let (tablet, tv_viewer) = (tablet(), television());
    // The television mirrors the tablet's own screen: the television case.
    assert_eq!(
        ask(&tv, &mut sent_tv, tv_viewer, screen_request::MIRROR, 1),
        ["mode tv mirror HEADLESS-1"]
    );
    assert_eq!(
        ask(&tv, &mut sent_tv, tv_viewer, screen_request::EXTEND, 0),
        ["mode tv extend"]
    );
    assert_eq!(
        ask(&tab, &mut sent_tab, tablet, screen_request::MIRROR, 0),
        ["mode dev mirror DP-1"]
    );
    assert_eq!(
        ask(&tab, &mut sent_tab, tablet, screen_request::SCALE, 150),
        ["scale dev 150"]
    );
    assert_eq!(
        ask(&tab, &mut sent_tab, tablet, screen_request::SCALE, 0),
        ["scale dev auto"]
    );
    assert_eq!(
        ask(&tab, &mut sent_tab, tablet, screen_request::PRIMARY, 1),
        ["primary dev on"]
    );
    assert_eq!(
        ask(&tab, &mut sent_tab, tablet, screen_request::PRIMARY, 0),
        ["primary dev off"]
    );
    // Ignored: what changes nothing, a screen not told of, and a scale or
    // main display for a device without a screen of its own.
    let none: [String; 0] = [];
    assert_eq!(
        ask(&tab, &mut sent_tab, tablet, screen_request::EXTEND, 0),
        none
    );
    assert_eq!(
        ask(&tab, &mut sent_tab, tablet, screen_request::MIRROR, 1),
        none
    );
    assert_eq!(
        ask(&tv, &mut sent_tv, tv_viewer, screen_request::MIRROR, 0),
        none
    );
    assert_eq!(
        ask(&tv, &mut sent_tv, tv_viewer, screen_request::MIRROR, 9),
        none
    );
    assert_eq!(
        ask(&tv, &mut sent_tv, tv_viewer, screen_request::SCALE, 150),
        none
    );
    assert_eq!(
        ask(&tv, &mut sent_tv, tv_viewer, screen_request::PRIMARY, 1),
        none
    );
}

#[test]
fn a_program_that_offers_no_scale_nor_main_display_ignores_them() {
    let (tab, tv) = screens(false);
    let (mut sent_tab, _) = told(&tab, &tv);
    for (action, value) in [(screen_request::SCALE, 125), (screen_request::PRIMARY, 1)] {
        sent_tab
            .asked
            .push(Message::ScreenRequest { action, value });
    }
    let news = tab.news(&mut sent_tab, tablet());
    assert!(ordered().is_empty());
    assert!(options(&news).is_none_or(|o| o.4 == 0));
    // A screen whose monitor is not known yet shows no screen of the list.
    let nowhere = Here {
        desk: Arc::clone(&tab.desk),
        monitor: Arc::new(|| None),
    };
    let msgs = nowhere.news(&mut Sent::default(), tablet());
    assert_eq!(options(&msgs).map(|o| o.1), Some(NO_SCREEN));
}

#[test]
fn a_device_on_the_only_monitor_listed_is_said_to_have_nothing_to_mirror() {
    let monitor = |key: &str| Monitor {
        key: key.into(),
        name: key.into(),
        primary: false,
    };
    let mut published = crate::bring::Published {
        monitors: vec![monitor("Meta-0")],
        ..Default::default()
    };
    let none = crate::bring::list::nothing_to_mirror(&published, Some("Meta-0"));
    assert_eq!(
        none.as_deref(),
        Some("the desktop lists no monitor but the one it shows (Meta-0)")
    );
    published.monitors.insert(0, monitor("eDP-1"));
    assert_eq!(
        crate::bring::list::nothing_to_mirror(&published, Some("Meta-0")),
        None
    );
}

#[test]
fn integer_scale_flag_is_sent_only_when_desktop_lacks_fractional_and_receiver_supports_it() {
    struct IntegerOnly(Arc<Fake>);
    impl Desktop for IntegerOnly {
        fn monitors(&self) -> crate::Result<Vec<Monitor>> {
            self.0.monitors()
        }
        fn windows(&self) -> crate::Result<Vec<Window>> {
            self.0.windows()
        }
        fn bring(&self, key: u64, monitor: &str) -> crate::Result<()> {
            self.0.bring(key, monitor)
        }
        fn can_scale(&self) -> bool {
            true
        }
        fn fractional_scale(&self) -> bool {
            false
        }
    }
    let fake = Arc::new(Fake::default());
    *fake.windows.lock().unwrap() = vec![window(0xa1, "Editor", "DP-1")];
    let desk = Desk::new("test", Box::new(IntegerOnly(fake)));
    let here = Here {
        desk: Arc::clone(&desk),
        monitor: Arc::new(|| Some("HEADLESS-1".into())),
    };
    let mut modern = Sent::default();
    let mut legacy = Sent::default();
    let modern_v = tablet();
    let legacy_v = Viewer {
        integer_scale: false,
        ..tablet()
    };
    here.news(&mut modern, modern_v);
    here.news(&mut legacy, legacy_v);
    desk.look(Instant::now());
    let modern_flags = options(&here.news(&mut modern, modern_v)).unwrap().4;
    let legacy_flags = options(&here.news(&mut legacy, legacy_v)).unwrap().4;
    assert_eq!(
        modern_flags,
        screen_flags::CAN_SCALE | screen_flags::INTEGER_SCALE
    );
    assert_eq!(legacy_flags, screen_flags::CAN_SCALE);
}
