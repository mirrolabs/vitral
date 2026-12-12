// SPDX-License-Identifier: AGPL-3.0-only
//! The desk and what receivers are told, over a desktop of plain values.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use vitral_proto::{window_request, Message, NO_SCREEN};

use super::*;

mod options;
#[cfg(feature = "video")]
mod served;

/// A desktop of two monitors whose windows the test sets, and which notes
/// the moves asked.
#[derive(Default)]
struct Fake {
    windows: Mutex<Vec<Window>>,
    moved: Mutex<Vec<(u64, String)>>,
    focus: Mutex<Option<String>>,
    broken: Mutex<bool>,
}

impl Desktop for Arc<Fake> {
    fn monitors(&self) -> crate::Result<Vec<Monitor>> {
        Ok(["DP-1", "HEADLESS-1"]
            .map(|key| Monitor {
                key: key.into(),
                name: format!("{key} screen"),
                primary: key == "DP-1",
            })
            .into())
    }

    fn windows(&self) -> crate::Result<Vec<Window>> {
        if *self.broken.lock().unwrap() {
            return Err("no answer".into());
        }
        Ok(self.windows.lock().unwrap().clone())
    }

    fn bring(&self, key: u64, monitor: &str) -> crate::Result<()> {
        self.moved.lock().unwrap().push((key, monitor.into()));
        let mut windows = self.windows.lock().unwrap();
        if let Some(w) = windows.iter_mut().find(|w| w.key == key) {
            (w.monitor, w.minimized) = (Some(monitor.into()), false);
        }
        Ok(())
    }

    fn text_focus(&self) -> Option<String> {
        self.focus.lock().unwrap().clone()
    }
}

fn window(key: u64, title: &str, monitor: &str) -> Window {
    Window {
        key,
        title: title.into(),
        app: "app".into(),
        monitor: Some(monitor.into()),
        minimized: false,
        elevated: false,
    }
}

/// A desk over a fake desktop with two windows, and a screen of it that
/// records `HEADLESS-1`, the monitor of a device.
fn desk() -> (Arc<Fake>, Here) {
    let fake = Arc::new(Fake::default());
    *fake.windows.lock().unwrap() = vec![
        window(0xa1, "Editor", "DP-1"),
        window(0xb2, "Terminal\tmain", "HEADLESS-1"),
    ];
    let desk = Desk::new("test", Box::new(Arc::clone(&fake)));
    let here = Here {
        desk,
        monitor: Arc::new(|| Some("HEADLESS-1".into())),
    };
    (fake, here)
}

/// A list's screens (name, shown on, here) and windows (id, title, screen).
type Told = (Vec<(String, String, bool)>, Vec<(u32, String, u8)>);

fn listed(msgs: &[Message]) -> Option<Told> {
    msgs.iter().find_map(|m| match m {
        Message::WindowList { screens, windows } => Some((
            screens
                .iter()
                .map(|s| (s.name.clone(), s.shown_on.clone(), s.here))
                .collect(),
            windows
                .iter()
                .map(|w| (w.id, w.title.clone(), w.screen))
                .collect(),
        )),
        _ => None,
    })
}

/// The tablet that extends the desktop onto HEADLESS-1.
fn tablet() -> Viewer<'static> {
    Viewer {
        device: "dev",
        name: "Tablet",
        extends: true,
        size: Some((2048, 1536)),
        integer_scale: true,
    }
}

fn request(action: u8, id: u32, screen: u8) -> Message {
    Message::WindowRequest { action, id, screen }
}

#[test]
fn a_receiver_is_told_the_list_once_and_its_screen_is_here() {
    let (_, here) = desk();
    assert!(here.desk.works());
    let mut sent = Sent::default();
    let t = Instant::now();
    // Nothing to tell until the desk looked, once a screen wants the list.
    assert!(here.news(&mut sent, tablet()).is_empty());
    here.desk.look(t);
    let (screens, windows) = listed(&here.news(&mut sent, tablet())).unwrap();
    assert_eq!(
        screens,
        [
            ("DP-1 screen".into(), "".into(), false),
            ("HEADLESS-1 screen".into(), "Tablet".into(), true)
        ]
    );
    // Its title without the tab, on the screen of its monitor.
    assert_eq!(
        windows,
        [(1, "Editor".into(), 0), (2, "Terminal main".into(), 1)]
    );
    assert!(here.news(&mut sent, tablet()).is_empty(), "told once");
}

#[test]
fn a_changed_list_goes_once_it_rested_and_at_once_when_asked() {
    let (fake, here) = desk();
    let mut sent = Sent::default();
    let t = Instant::now();
    let at = |ms| t + Duration::from_millis(ms);
    here.news(&mut sent, tablet());
    here.desk.look(at(0));
    here.news(&mut sent, tablet());
    here.desk.look(at(300));
    assert!(here.news(&mut sent, tablet()).is_empty());
    fake.windows.lock().unwrap()[0].title = "Editor *".into();
    here.desk.look(at(600));
    assert!(here.news(&mut sent, tablet()).is_empty(), "held");
    here.desk.look(at(900));
    let (_, windows) = listed(&here.news(&mut sent, tablet())).unwrap();
    assert_eq!(windows[0].1, "Editor *");
    // Asked: told again at once, and the desktop looked at now.
    fake.windows
        .lock()
        .unwrap()
        .push(window(0xc3, "Mail", "DP-1"));
    sent.asked.push(request(window_request::LIST, 0, 0));
    let (_, windows) = listed(&here.news(&mut sent, tablet())).unwrap();
    assert_eq!(windows.len(), 2, "what it has, again");
    here.desk.look(at(950));
    let (_, windows) = listed(&here.news(&mut sent, tablet())).unwrap();
    assert_eq!(windows.len(), 3, "not held");
}

#[test]
fn windows_are_brought_here_or_moved_to_a_screen_of_the_list() {
    let (fake, here) = desk();
    let mut sent = Sent::default();
    let t = Instant::now();
    here.news(&mut sent, tablet());
    here.desk.look(t);
    here.news(&mut sent, tablet());
    // Bring window 1 here; window 2 to screen 0.
    sent.asked.push(request(window_request::BRING, 1, 0));
    sent.asked.push(request(window_request::MOVE, 2, 0));
    here.news(&mut sent, tablet());
    here.desk.look(t + Duration::from_millis(10));
    assert_eq!(
        *fake.moved.lock().unwrap(),
        [(0xa1, "HEADLESS-1".into()), (0xb2, "DP-1".into())]
    );
    // The list after the moves goes at once.
    let (_, windows) = listed(&here.news(&mut sent, tablet())).unwrap();
    assert_eq!(
        windows,
        [(1, "Editor".into(), 1), (2, "Terminal main".into(), 0)]
    );
}

#[test]
fn unknown_windows_and_screens_are_ignored() {
    let (fake, here) = desk();
    let mut sent = Sent::default();
    let t = Instant::now();
    // A screen before any list was told: none to move to.
    sent.asked.push(request(window_request::MOVE, 1, 0));
    here.news(&mut sent, tablet());
    here.desk.look(t);
    here.news(&mut sent, tablet());
    sent.asked.push(request(window_request::BRING, 77, 0));
    sent.asked.push(request(window_request::MOVE, 1, 9));
    here.news(&mut sent, tablet());
    // A window closed since the list: its identifier names nothing.
    fake.windows.lock().unwrap().remove(0);
    here.desk.look(t + Duration::from_millis(300));
    sent.asked.push(request(window_request::BRING, 1, 0));
    here.news(&mut sent, tablet());
    here.desk.look(t + Duration::from_millis(310));
    assert!(fake.moved.lock().unwrap().is_empty());
    // A screen whose monitor is not known yet brings nothing here.
    let nowhere = Here {
        desk: Arc::clone(&here.desk),
        monitor: Arc::new(|| None),
    };
    let mut sent = Sent::default();
    sent.asked.push(request(window_request::BRING, 2, 0));
    let msgs = nowhere.news(
        &mut sent,
        Viewer {
            device: "other",
            name: "Phone",
            extends: false,
            size: None,
            integer_scale: true,
        },
    );
    here.desk.look(t + Duration::from_millis(320));
    assert!(fake.moved.lock().unwrap().is_empty());
    let (screens, windows) = listed(&msgs).unwrap();
    assert!(screens.iter().all(|s| !s.2), "nothing here");
    assert_eq!(windows[0].2, 1);
}

#[test]
fn text_focus_is_said_on_its_screen_and_lost_after_a_second_look() {
    let (fake, here) = desk();
    let mut sent = Sent::default();
    let t = Instant::now();
    let at = |ms| t + Duration::from_millis(ms);
    let focus = |msgs: Vec<Message>| {
        msgs.into_iter().find_map(|m| match m {
            Message::TextFocus { focused } => Some(focused),
            _ => None,
        })
    };
    here.news(&mut sent, tablet());
    *fake.focus.lock().unwrap() = Some("HEADLESS-1".into());
    here.desk.look(at(0));
    assert_eq!(focus(here.news(&mut sent, tablet())), Some(true));
    *fake.focus.lock().unwrap() = None;
    here.desk.look(at(300));
    assert_eq!(focus(here.news(&mut sent, tablet())), None, "held");
    here.desk.look(at(600));
    assert_eq!(focus(here.news(&mut sent, tablet())), Some(false));
    // A field of another screen is not this one's.
    *fake.focus.lock().unwrap() = Some("DP-1".into());
    here.desk.look(at(900));
    assert_eq!(focus(here.news(&mut sent, tablet())), None);
}

#[test]
fn a_desktop_that_does_not_answer_is_asked_again_later() {
    let fake = Arc::new(Fake::default());
    *fake.broken.lock().unwrap() = true;
    let desk = Desk::new("test", Box::new(Arc::clone(&fake)));
    assert!(!desk.works());
    let t = Instant::now();
    *fake.broken.lock().unwrap() = false;
    desk.look(t + Duration::from_secs(1));
    assert!(!desk.works(), "not asked again so soon");
    desk.look(t + Duration::from_secs(6));
    assert!(desk.works());
    // A window on no listed monitor is on no screen.
    *fake.windows.lock().unwrap() = vec![Window {
        monitor: None,
        ..window(5, "Lost", "")
    }];
    desk.ask();
    desk.look(t + Duration::from_secs(7));
    let Message::WindowList { windows, .. } = list::list_for(&desk.published(t), None) else {
        panic!("a list");
    };
    assert_eq!(windows[0].screen, NO_SCREEN);
}

#[test]
fn the_desk_wakes_its_watchers_when_the_list_changes() {
    let (_, here) = desk();
    let woken = Arc::new(Mutex::new(0));
    let count = Arc::clone(&woken);
    let watcher: Arc<dyn Fn() + Send + Sync> = Arc::new(move || *count.lock().unwrap() += 1);
    here.desk.watch(&watcher);
    let t = Instant::now();
    here.desk.ask();
    here.desk.look(t);
    assert_eq!(*woken.lock().unwrap(), 1);
    here.desk.look(t + Duration::from_millis(300));
    drop(watcher);
    here.desk.ask();
    here.desk.look(t + Duration::from_millis(600));
    assert_eq!(*woken.lock().unwrap(), 1, "nothing new, then gone");
}

#[test]
fn desk_remembers_and_restores_windows_across_reconnect() {
    let (fake, here) = desk();
    // Terminal (0xb2) sits on HEADLESS-1; remember right before idle reap.
    here.desk.remember_monitor("phone", 0, Some("HEADLESS-1"));
    // Compositor moves Terminal back to DP-1 when HEADLESS-1 closes.
    for w in fake.windows.lock().unwrap().iter_mut() {
        w.monitor = Some("DP-1".into());
    }
    // Phone reconnects; its new monitor resolves asynchronously.
    let connector = Arc::new(std::sync::OnceLock::new());
    let lookup: Monitored = {
        let c = Arc::clone(&connector);
        Arc::new(move || c.get().cloned())
    };
    here.desk.restore_when_ready("phone", 0, lookup);
    let t = Instant::now();
    here.desk.look(t);
    assert!(fake.moved.lock().unwrap().is_empty());

    let _ = connector.set("HEADLESS-1".into());
    here.desk.look(t + Duration::from_millis(300));
    assert_eq!(
        *fake.moved.lock().unwrap(),
        vec![(0xb2, "HEADLESS-1".into())]
    );
    // Consumed: a second look does not move it again.
    fake.moved.lock().unwrap().clear();
    here.desk.look(t + Duration::from_millis(600));
    assert!(fake.moved.lock().unwrap().is_empty());
}
