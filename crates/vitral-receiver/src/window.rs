// SPDX-License-Identifier: AGPL-3.0-only
//! The windows: each shows the picture of an output the network side
//! composes, and sends the pointer and keyboard to the sender. With one
//! screen, one window shows the first output, at its size. With several
//! (`--monitors`, [`crate::screens`]), each monitor has a window full
//! screen on it, showing its screen's output, and monitors plugged in or
//! out are followed: their screens are announced again.

mod hands;
mod view;

use std::collections::BTreeSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use vitral_proto::Screen;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::monitor::MonitorHandle;
use winit::window::WindowId;

use crate::button::{self, Owner};
use crate::screens::{self, Monitor};
use crate::{input, Result, Shared};
use hands::Hands;
use view::{Opening, View};

pub const AVAILABLE: bool = true;

/// How often the monitors are looked at, to follow those plugged in or out.
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// What the windows are: one, the screens given, or the monitors'.
pub enum Windows {
    One,
    Given(Vec<Screen>),
    Monitors,
}

/// Shows the shared pictures until a window is closed or the network side
/// finishes.
pub fn run(shared: &Mutex<Shared>, windows: Windows) -> Result<()> {
    let event_loop = EventLoop::new()?;
    let proxy = event_loop.create_proxy();
    shared.lock().map_err(|_| "lock poisoned")?.wake = Some(Box::new(move || {
        // Fails only once the windows are gone, when nobody needs waking.
        let _ = proxy.send_event(());
    }));
    let (several, follows) = match windows {
        Windows::One => (None, false),
        Windows::Given(screens) => (
            Some(screens.into_iter().map(|s| (s, None)).collect()),
            false,
        ),
        Windows::Monitors => (Some(Vec::new()), true),
    };
    let mut app = App {
        shared,
        several,
        follows,
        looked: None,
        views: Vec::new(),
        cursor: None,
        cursor_focused: false,
        hands: Hands::default(),
        owner: None,
        usb: false,
        speaker: button::Shown::default(),
        error: None,
    };
    event_loop.run_app(&mut app)?;
    match app.error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

struct App<'a> {
    shared: &'a Mutex<Shared>,
    /// The screens, each with the monitor it is on, with several; `None`
    /// for the one window.
    several: Option<Vec<(Screen, Option<MonitorHandle>)>>,
    /// Whether the screens are the monitors', and when they were last
    /// looked at.
    follows: bool,
    looked: Option<Instant>,
    views: Vec<View>,
    /// Cursor name last applied to the windows, and whether one had the
    /// focus then.
    cursor: Option<String>,
    cursor_focused: bool,
    hands: Hands,
    /// Where the computer's sound is, while the sender says so, for the
    /// speaker button; and when the button shows.
    owner: Option<Owner>,
    speaker: button::Shown,
    /// Whether the titles say the sender is linked by a USB cable.
    usb: bool,
    error: Option<super::BoxError>,
}

/// The windows' title: "Vitral", "USB" while the sender is linked by a
/// USB cable, and where the computer's sound is ([`Owner::title`]).
fn title(usb: bool, owner: Option<&Owner>) -> String {
    let usb = if usb { " · USB" } else { "" };
    match owner.and_then(Owner::title) {
        Some(sound) => format!("Vitral{usb} · {sound}"),
        None => format!("Vitral{usb}"),
    }
}

/// A window to bring up to date: its screen, its output, and the picture.
type Fresh = (
    Option<u16>,
    Option<u16>,
    Option<(Vec<u32>, (u32, u32), u64)>,
);

impl App<'_> {
    fn fail(&mut self, event_loop: &ActiveEventLoop, e: impl Into<super::BoxError>) {
        self.error = Some(e.into());
        event_loop.exit();
    }

    /// The screens, without their monitors.
    fn screens(&self) -> Vec<Screen> {
        self.several
            .iter()
            .flatten()
            .map(|(screen, _)| *screen)
            .collect()
    }

    /// Picks up what the network side changed: new pictures, a cursor,
    /// where the sound is, or the end of the run.
    fn sync(&mut self, event_loop: &ActiveEventLoop) {
        let Ok(state) = self.shared.lock() else {
            return self.fail(event_loop, "lock poisoned");
        };
        if state.finished {
            return event_loop.exit();
        }
        let outputs: BTreeSet<u16> = state.pictures.keys().copied().collect();
        let screens = self.screens();
        let slots: Vec<(Option<u16>, Option<u16>)> = match &self.several {
            None => vec![(None, state.output)],
            Some(_) => screens
                .iter()
                .map(|s| (Some(s.id), screens::output_of(s.id, &screens, &outputs)))
                .collect(),
        };
        let mut fresh: Vec<Fresh> = Vec::new();
        for (screen, output) in slots {
            let picture = output.and_then(|o| state.pictures.get(&o));
            let view = self.views.iter().find(|v| v.screen == screen);
            let changed = match (view, picture) {
                (Some(v), Some(p)) => v.output != output || v.seen != p.generation,
                (None, Some(p)) => p.generation > 0,
                (Some(v), None) => v.output.is_some(),
                (None, None) => false,
            };
            if changed {
                let copy = picture.map(|p| (p.pixels.clone(), (p.width, p.height), p.generation));
                fresh.push((screen, output, copy));
            }
        }
        let focused = self.hands.focused;
        let cursor = (state.cursor != self.cursor || focused != self.cursor_focused)
            .then(|| state.cursor.clone());
        let owner = state
            .sound
            .clone()
            .map(|(state, name)| Owner { state, name });
        let usb = std::mem::replace(&mut self.usb, state.usb);
        let retitle = usb != state.usb;
        drop(state);
        let moved = owner != self.owner;
        if moved {
            self.owner = owner;
            self.speaker.poke(Instant::now());
        }
        for (screen, output, picture) in fresh {
            if let Err(e) = self.show(event_loop, screen, output, picture) {
                return self.fail(event_loop, e);
            }
        }
        if let Some(name) = cursor {
            for view in &self.views {
                // The window's own cursor is hidden only while its pointer
                // moves the sender's: in the background, where hovering
                // sends nothing, a hidden cursor would leave no cursor.
                match name.as_deref() {
                    Some("none") if focused => view.window.set_cursor_visible(false),
                    name => {
                        let name = name.filter(|&n| n != "none").unwrap_or("default");
                        view.window.set_cursor(input::cursor_icon(name));
                        view.window.set_cursor_visible(true);
                    }
                }
            }
            self.cursor = name;
            self.cursor_focused = focused;
        }
        if moved || retitle {
            let title = title(self.usb, self.owner.as_ref());
            for view in &self.views {
                view.window.set_title(&title);
                view.window.request_redraw();
            }
        }
    }

    /// Shows `picture` of `output` in the window of `screen`, opened if it
    /// is not yet.
    fn show(
        &mut self,
        event_loop: &ActiveEventLoop,
        screen: Option<u16>,
        output: Option<u16>,
        picture: Option<(Vec<u32>, (u32, u32), u64)>,
    ) -> Result<()> {
        let index = match self.views.iter().position(|v| v.screen == screen) {
            Some(index) => index,
            None => {
                let Some((_, size, _)) = &picture else {
                    return Ok(());
                };
                let placed = self
                    .several
                    .iter()
                    .flatten()
                    .find(|(s, _)| Some(s.id) == screen);
                let how = match placed {
                    Some((_, Some(monitor))) => Opening::FullScreen(monitor.clone()),
                    Some((s, None)) => Opening::Sized(s.width, s.height),
                    None => Opening::Sized(size.0, size.1),
                };
                let view = View::open(event_loop, screen, how)?;
                view.window.set_title(&title(self.usb, self.owner.as_ref()));
                // The cursor the others show.
                let name = self.cursor.as_deref().filter(|&n| n != "none");
                view.window
                    .set_cursor(input::cursor_icon(name.unwrap_or("default")));
                let hidden = self.cursor.as_deref() == Some("none") && self.hands.focused;
                view.window.set_cursor_visible(!hidden);
                self.views.push(view);
                self.views.len() - 1
            }
        };
        let view = &mut self.views[index];
        view.output = output;
        (view.picture, view.size, view.seen) = picture.unwrap_or_default();
        view.window.request_redraw();
        Ok(())
    }

    /// Whether `view` is the main screen's, which has the speaker button.
    fn is_main(&self, view: &View) -> bool {
        view.screen == self.several.iter().flatten().next().map(|(s, _)| s.id)
    }

    /// Looks at the monitors; when they changed, their screens are
    /// announced again and the windows follow.
    fn look_at_monitors(&mut self, event_loop: &ActiveEventLoop) {
        let first = self.looked.replace(Instant::now()).is_none();
        let primary = event_loop.primary_monitor();
        let handles: Vec<MonitorHandle> = event_loop.available_monitors().collect();
        let monitors: Vec<Monitor> = handles
            .iter()
            .map(|h| Monitor {
                width: h.size().width,
                height: h.size().height,
                scale: h.scale_factor(),
                x: h.position().x,
                y: h.position().y,
                primary: primary.as_ref() == Some(h),
            })
            .collect();
        let now: Vec<(Screen, Option<MonitorHandle>)> = screens::of_monitors(&monitors)
            .into_iter()
            .map(|(index, screen)| (screen, Some(handles[index].clone())))
            .collect();
        let before = self.screens();
        if !first && now.iter().map(|(s, _)| *s).eq(before.iter().copied()) {
            return;
        }
        let list: Vec<Screen> = now.iter().map(|(s, _)| *s).collect();
        eprintln!(
            "vitral-receiver: {} monitor(s): {}",
            list.len(),
            list.iter()
                .map(|s| format!("{}x{} at {},{}", s.width, s.height, s.x, s.y))
                .collect::<Vec<_>>()
                .join(", ")
        );
        // A window whose screen went or changed closes; one opens where it
        // is now.
        self.views.retain(|v| {
            let was = before.iter().find(|s| Some(s.id) == v.screen);
            was.is_some() && was == list.iter().find(|s| Some(s.id) == v.screen)
        });
        self.several = Some(now);
        if let Ok(mut state) = self.shared.lock() {
            let count = state.screens.as_ref().map_or(0, |(n, _)| n + 1);
            state.screens = Some((count, list));
        }
        self.sync(event_loop);
    }

    /// The speaker button's part of an event of the main window; true if
    /// it was a click on it, which goes no further.
    fn on_speaker(&mut self, index: usize, event: &WindowEvent) -> bool {
        let view = &self.views[index];
        let (width, scale) = (view.inner().0, view.window.scale_factor());
        let before = self.speaker().is_some();
        let clicked = match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.speaker.over = button::hit((position.x, position.y), width, scale);
                self.speaker.poke(Instant::now());
                false
            }
            WindowEvent::CursorLeft { .. } => {
                self.speaker.over = false;
                false
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } if self.speaker.over && before => {
                let want = self.owner.as_ref().and_then(Owner::click);
                if let Ok(mut state) = self.shared.lock() {
                    state.want = want;
                }
                true
            }
            _ => false,
        };
        if before != self.speaker().is_some() {
            self.views[index].window.request_redraw();
        }
        clicked
    }

    /// The speaker button, if it is to be drawn now.
    fn speaker(&self) -> Option<&Owner> {
        let owner = self.owner.as_ref()?;
        let usable = owner.click().is_some();
        (usable && self.speaker.visible(Instant::now())).then_some(owner)
    }

    fn draw(&mut self, id: WindowId) -> Result<()> {
        let speaker = self.speaker().cloned();
        let Some(index) = self.views.iter().position(|v| v.window.id() == id) else {
            return Ok(());
        };
        let main = self.is_main(&self.views[index]);
        self.views[index].draw(speaker.as_ref().filter(|_| main))
    }

    /// Turns an event of window `id` into protocol input, if the sender
    /// accepts it.
    fn input(&mut self, id: WindowId, event: &WindowEvent) {
        let Some(index) = self.views.iter().position(|v| v.window.id() == id) else {
            return;
        };
        let mut msgs = Vec::new();
        if let WindowEvent::Focused(focused) = event {
            self.views[index].focused = *focused;
            let any = self.views.iter().any(|v| v.focused);
            if self.hands.focused && !any {
                msgs = self.hands.release_all();
            }
            self.hands.focused = any;
        }
        if self.is_main(&self.views[index]) && self.on_speaker(index, event) {
            return;
        }
        let enabled = match self.shared.lock() {
            Ok(state) => state.input_enabled,
            Err(_) => return,
        };
        if !enabled {
            return self.hands.clear();
        }
        let view = &self.views[index];
        if let Some(output) = view.output {
            msgs.extend(self.hands.translate(event, output, view.inner(), view.size));
        }
        if let Ok(mut state) = self.shared.lock() {
            state.input.extend(msgs);
        }
    }
}

impl ApplicationHandler for App<'_> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.follows && self.looked.is_none() {
            self.look_at_monitors(event_loop);
        }
        self.sync(event_loop);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, (): ()) {
        self.sync(event_loop);
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        if !matches!(cause, StartCause::ResumeTimeReached { .. }) {
            return;
        }
        if self.follows && self.looked.is_some_and(|at| at.elapsed() >= LOOK_EVERY) {
            self.look_at_monitors(event_loop);
        }
        // The speaker button's time may be up: drawn again without it.
        for view in &self.views {
            view.window.request_redraw();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let look = self
            .looked
            .filter(|_| self.follows)
            .map(|at| at + LOOK_EVERY);
        let hide = self.speaker.hides_at().filter(|&at| at > Instant::now());
        let flow = match (look, hide) {
            (Some(a), Some(b)) => ControlFlow::WaitUntil(a.min(b)),
            (Some(at), None) | (None, Some(at)) => ControlFlow::WaitUntil(at),
            (None, None) => ControlFlow::Wait,
        };
        event_loop.set_control_flow(flow);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        match event {
            // Escape is sent to the applications; a window closes with its
            // close button, and the program with it.
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.draw(id) {
                    self.fail(event_loop, e);
                }
            }
            WindowEvent::Resized(_) => {
                if let Some(view) = self.views.iter().find(|v| v.window.id() == id) {
                    view.window.request_redraw();
                }
            }
            event => {
                let focus_changed = matches!(event, WindowEvent::Focused(_));
                self.input(id, &event);
                if focus_changed {
                    self.sync(event_loop);
                }
            }
        }
    }
}
