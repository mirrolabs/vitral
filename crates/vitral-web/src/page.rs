// SPDX-License-Identifier: AGPL-3.0-only
//! The page: canvas, overlay, cursor and input. The link and the receiver
//! core run on the link side ([`crate::link`]), in a Web Worker where the
//! browser has one, so the page only shows what the link side sends and sends
//! what the user does.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use js_sys::{Array, Uint8Array};
use vitral_proto::Rect;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{
    CanvasRenderingContext2d, Document, HtmlCanvasElement, HtmlElement, MessageEvent, Storage,
    Window, Worker, WorkerOptions, WorkerType,
};

use crate::bridge::{self, Post};
use crate::{gl, link};

mod act;
mod awake;
mod canvas;
mod cursor;
mod device;
mod device_keyboard;
mod fingers;
mod fit;
mod fling;
mod hooks;
mod input;
mod kept;
mod keyboard;
mod menu;
mod overlay;
mod pen;
mod pointer;
mod response;
mod tabs;
mod via;
mod video;
mod wake;
mod windows;
mod worker;
mod zoom;
use canvas::{canvas_hints, drawn_desynchronized};
use kept::{device_identity, sender_named};
use worker::{attach_worker, new_worker, start_in_page};

use crate::texts::Texts;
use awake::Awake;
use cursor::CursorPicture;
pub use hooks::{
    display_rate, engine_place, kept_awake, link_state, local_network, page_language, picture,
    presented, renderer, shown, startup, timings, transport_kind, video_frames,
};
pub use via::served_via;

const TRUSTED_KEY: &str = "vitral.trusted";
/// The sender named by the address the page was last opened with.
pub(super) const SENDER_KEY: &str = "vitral.sender";
/// A worker that is not ready by then is given up for the page.
const WORKER_WAIT_MS: i32 = 5000;

/// How the canvas is drawn.
enum Drawing {
    /// With the 2D canvas: the link side sends RGBA.
    Canvas(CanvasRenderingContext2d),
    /// With WebGL, where the GPU puts the colours in place.
    Gl(gl::Surface),
}

/// Where the link side runs.
enum LinkSide {
    /// Starting, in a worker if there is one; messages wait until it is
    /// ready.
    Starting(Option<Worker>, Vec<JsValue>),
    Worker(Worker),
    /// In the page, where workers are missing or failed.
    Page(link::Shared),
}

struct Page {
    window: Window,
    document: Document,
    canvas: HtmlCanvasElement,
    drawing: Drawing,
    overlay: HtmlElement,
    storage: Option<Storage>,
    texts: &'static Texts,
    link: LinkSide,
    /// The link side's start message, kept to start it again in the page.
    start: JsValue,
    /// Output shown on the canvas.
    output: Option<u16>,
    size: (u32, u32),
    input_enabled: bool,
    /// Cursor the sender asked for, as a CSS name.
    shape: String,
    /// The CSS cursor last set on the canvas.
    cursor_css: String,
    cursor: Option<CursorPicture>,
    /// The cursor picture as a CSS cursor: picture number, size on the
    /// page, and the CSS value.
    local_cursor: Option<(u64, u32, u32, String)>,
    /// Whether the link side was told that the page shows the cursor.
    told_local: Option<bool>,
    /// True while the user points with a mouse, false with touch or a pen,
    /// where no pointer of the page's own is seen.
    mouse: bool,
    /// True while the page's pointer is over the picture.
    over: bool,
    /// When the page was hidden, as a phone going to sleep, in ms.
    hidden_at: Option<f64>,
    /// The screen kept on while a computer's screen is shown.
    awake: Awake,
    pointer: Option<(i32, i32)>,
    /// A finger on the picture, which taps or drags ([`crate::touch`]).
    touch: crate::touch::Touch,
    /// Scrolling that goes on after a quick slide.
    fling: fling::Fling,
    /// Fingers, for a computer that takes them as they are.
    fingers: fingers::Fingers,
    /// The device's keyboard, for the computer.
    keyboard: keyboard::Keyboard,
    /// The computer's name, as it introduced itself ([`bridge::PEER`]).
    computer: String,
    /// The view two fingers make of the picture.
    zoom: zoom::Zoom,
    /// How long the computer takes to answer input ([`response`]).
    response: response::Response,
    buttons: BTreeSet<u32>,
    keys: BTreeSet<u32>,
    /// Questions from tests waiting for the link side's answer.
    queries: BTreeMap<u32, js_sys::Function>,
    next_query: u32,
    /// Milliseconds spent handing pixels to the browser.
    upload: f64,
    /// The video layers whose picture, given since the last present, the
    /// link side has not been told was shown ([`video`]).
    pub(super) unshown: Vec<(u32, f64)>,
    /// How evenly the videos drawn straight show, for tests.
    pub(super) cadence: crate::cadence::Cadence,
    /// True when a WebGL repaint is already scheduled for the next frame.
    pub(super) raf_pending: bool,
    /// Defers dissolving `#overlay` until WebGL presents the finished frame.
    pub(super) pending_reveal: bool,
    /// Escalating recovery state for background wakeups and wedged workers.
    recovery: crate::recovery::Recovery,
    /// How long the browser holds the page's next session.
    throttle: crate::throttle::Throttle,
}

type Shared = Rc<RefCell<Page>>;

thread_local! {
    /// The running page, for the functions tests call.
    static RUNNING: RefCell<Option<Shared>> = const { RefCell::new(None) };
}

fn running() -> Option<Shared> {
    RUNNING.with(|r| r.borrow().clone())
}

/// WebGL where the GPU runs it, the 2D canvas elsewhere; `?renderer=` chooses.
fn choose_drawing(
    search: &str,
    document: &Document,
    canvas: &HtmlCanvasElement,
    hints: &js_sys::Object,
) -> Result<Drawing, JsValue> {
    let asked = |name: &str| search.contains(&format!("renderer={name}"));
    if !asked("2d") && gl::probe(document, asked("webgl")).is_ok() {
        if let Ok(surface) = gl::Surface::new(canvas, hints) {
            return Ok(Drawing::Gl(surface));
        }
    }
    let context = canvas
        .get_context_with_context_options("2d", hints)?
        .ok_or("no 2D context")?
        .dyn_into()?;
    Ok(Drawing::Canvas(context))
}

/// Starts the receiver on the page that loaded it; `model` is the device's
/// model and `architecture` its processor's ("arm"), where the browser says;
/// `marks`, what the page did before, as [what, ms since it started];
/// `worker`, the link side's worker, if the page started it already.
#[wasm_bindgen]
pub fn start(
    model: Option<String>,
    architecture: Option<String>,
    marks: Option<Array>,
    worker: Option<Worker>,
) -> Result<(), JsValue> {
    let window = web_sys::window().ok_or("no window")?;
    let document = window.document().ok_or("no document")?;
    let canvas: HtmlCanvasElement = element(&document, "screen")?;
    let search = window.location().search().unwrap_or_default();
    let desync = search.contains("desync=1");
    let drawing = choose_drawing(&search, &document, &canvas, &canvas_hints(desync)?)?;
    let drawn = drawn_desynchronized(&canvas, &drawing);
    let overlay: HtmlElement = element(&document, "overlay")?;
    let keyboard = keyboard::Keyboard::new(&document)?;
    let storage = window.local_storage().ok().flatten();
    let texts = crate::texts::of(hooks::language());

    let identity = device_identity(storage.as_ref())?;
    let trust = storage
        .as_ref()
        .and_then(|s| s.get_item(TRUSTED_KEY).ok().flatten())
        .unwrap_or_default();
    // The sender that served the page, over plain HTTP, takes a WebSocket.
    let location = window.location();
    let websocket = match location.protocol()?.as_str() {
        "http:" => format!("ws://{}/link", location.host()?),
        _ => String::new(),
    };
    let sender = sender_named(&location, storage.as_ref());
    if websocket.is_empty() && sender.is_empty() {
        overlay.set_text_content(Some(texts.scan));
        return Ok(());
    }
    let rgba = matches!(drawing, Drawing::Canvas(_));
    let (name, (screen_width, screen_height)) =
        device::describe(&window, &search, model.as_deref(), architecture.as_deref());
    let start = bridge::message(
        bridge::START,
        &[
            websocket.into(),
            identity.into(),
            trust.into(),
            rgba.into(),
            sender.into(),
            name.into(),
            screen_width.into(),
            screen_height.into(),
            gl::why_not(rgba, &search).into(),
            window.performance().map_or(0.0, |p| p.time_origin()).into(),
            marks.map_or(JsValue::UNDEFINED, JsValue::from),
        ],
    );
    // `?engine=page` keeps the link in the page, for tests.
    let worker = if search.contains("engine=page") {
        None
    } else {
        new_worker(worker)
    };
    let page = Rc::new(RefCell::new(Page {
        window: window.clone(),
        document,
        canvas,
        drawing,
        overlay,
        storage,
        texts,
        link: LinkSide::Starting(worker.clone(), Vec::new()),
        start,
        output: None,
        size: (0, 0),
        input_enabled: false,
        shape: String::from("default"),
        cursor_css: String::new(),
        cursor: None,
        local_cursor: None,
        told_local: None,
        // A phone or a tablet, until a mouse moves.
        mouse: device::has_mouse(&window),
        over: false,
        hidden_at: None,
        awake: Awake::default(),
        pointer: None,
        touch: crate::touch::Touch::default(),
        fling: fling::Fling::default(),
        fingers: fingers::Fingers::default(),
        keyboard,
        computer: String::new(),
        zoom: zoom::Zoom::default(),
        response: response::Response::default(),
        buttons: BTreeSet::new(),
        keys: BTreeSet::new(),
        queries: BTreeMap::new(),
        next_query: 0,
        upload: 0.0,
        cadence: Default::default(),
        unshown: Vec::new(),
        raf_pending: false,
        pending_reveal: false,
        recovery: crate::recovery::Recovery::default(),
        throttle: crate::throttle::Throttle::default(),
    }));
    RUNNING.with(|running| *running.borrow_mut() = Some(Rc::clone(&page)));
    page.borrow_mut().show(texts.waiting, None);
    match worker {
        Some(worker) => attach_worker(&page, &worker),
        None => start_in_page(&page),
    }
    canvas::say(&mut page.borrow_mut(), desync, drawn);
    input::attach(&page)?;
    keyboard::attach(&page)?;
    device_keyboard::attach(&page)?;
    fling::attach(&page);
    Ok(())
}

/// The element of the page with this `id`.
fn element<T: JsCast>(document: &Document, id: &str) -> Result<T, JsValue> {
    Ok(document
        .get_element_by_id(id)
        .ok_or_else(|| format!("no element {id}"))?
        .dyn_into()?)
}

/// Handles a message from the link side.
fn handle(page: &Shared, message: &JsValue) {
    let Some((tag, args)) = bridge::split(message) else {
        return;
    };
    let Ok(mut p) = page.try_borrow_mut() else {
        // Busy with an event: try again after it.
        let page = Rc::clone(page);
        let message = message.clone();
        bridge::soon(move || handle(&page, &message));
        return;
    };
    if tag != bridge::BATCH {
        p.on_message(&tag, &args);
        return;
    }
    // The messages of one turn of the link side: all applied in this task,
    // before the next animation frame presents the picture.
    for message in Array::from(&args.get(0)).iter() {
        if let Some((tag, args)) = bridge::split(&message) {
            p.on_message(&tag, &args);
        }
    }
}

/// Argument `i` of a message, as text.
fn text(args: &Array, i: u32) -> String {
    args.get(i).as_string().unwrap_or_default()
}

/// Argument `i` of a message, as a number.
fn number(args: &Array, i: u32) -> u32 {
    args.get(i).as_f64().unwrap_or(0.0) as u32
}

impl Page {
    /// Acts on a message from the link side (see [`crate::bridge`]).
    fn on_message(&mut self, tag: &str, args: &Array) {
        match tag {
            bridge::SHOW => self.on_show(&text(args, 0), &text(args, 1)),
            bridge::TRUSTED => {
                if let Some(s) = &self.storage {
                    let _ = s.set_item(TRUSTED_KEY, &text(args, 0));
                }
            }
            bridge::PEER => self.computer = text(args, 0),
            bridge::CONNECTED => {
                self.input_enabled = args.get(0).as_bool().unwrap_or(false);
                self.fingers.reset(args.get(1).as_bool().unwrap_or(false));
                // Known once the second word of features comes.
                self.touch.set_finger_scroll(false);
                pen::connected(args.get(4).as_bool().unwrap_or(false));
                // A new session says its text cursor afresh.
                self.keyboard.caret = None;
                self.keyboard.text = args.get(2).as_bool().unwrap_or(false);
                via::connected(&self.document, args.get(3).as_string().as_deref());
                self.apply_cursor();
                self.apply_keyboard();
                self.tell_link(args.get(3).as_string());
                self.windows_reset();
            }
            bridge::PEN_TAKEN => pen::connected(args.get(0).as_bool().unwrap_or(false)),
            bridge::FINGER_SCROLL => {
                let on = args.get(0).as_bool().unwrap_or(false);
                self.touch.set_finger_scroll(on);
            }
            bridge::FAILED_SESSIONS => self.throttle.failed(js_sys::Date::now(), number(args, 0)),
            bridge::OUTPUT => {
                self.on_output(number(args, 0) as u16, number(args, 1), number(args, 2));
            }
            bridge::CURSOR => self.on_cursor(args),
            bridge::CERTIFICATES => kept::certificates(args),
            bridge::SHAPE => {
                self.shape = text(args, 0);
                self.apply_cursor();
            }
            t if video::drawn_over(t) => self.on_video(tag, args),
            t if windows::from_link(t) => self.on_windows(tag, args),
            bridge::CARET => {
                let n = |i| number(args, i) as i32;
                let middle = (n(1) + n(3) / 2, n(2) + n(4) / 2);
                self.keyboard.caret = args.get(0).as_bool().unwrap_or(false).then_some(middle);
                self.follow_caret();
            }
            bridge::DRAW => {
                let area = Rect {
                    x: number(args, 0),
                    y: number(args, 1),
                    w: number(args, 2),
                    h: number(args, 3),
                };
                if let Ok(pixels) = args.get(4).dyn_into::<Uint8Array>() {
                    self.draw(area, &pixels);
                }
                // Drawn: the link side may send the next changes.
                let pixels = f64::from(area.w) * f64::from(area.h);
                self.post_link(bridge::message(bridge::DRAWN, &[pixels.into()]));
            }
            bridge::ANSWER => {
                if let Some(resolve) = self.queries.remove(&number(args, 0)) {
                    let _ = resolve.call1(&JsValue::NULL, &args.get(1));
                }
            }
            _ => {}
        }
    }

    /// The output shown, and its size: the canvas takes a new size only, as
    /// setting it clears the picture a reconnect would otherwise keep.
    fn on_output(&mut self, output: u16, width: u32, height: u32) {
        let resized = self.size != (width, height);
        self.output = Some(output);
        self.size = (width, height);
        self.awake.keep(&self.window);
        tabs::took();
        if !resized {
            return;
        }
        self.canvas.set_width(width);
        self.canvas.set_height(height);
        self.zoom = zoom::Zoom::default();
        self.refresh_view();
        if let Drawing::Gl(surface) = &mut self.drawing {
            if !surface.resize(width, height) {
                gl::reload_with_canvas(&self.window);
            }
        }
    }

    /// A new picture of the sender's cursor.
    fn on_cursor(&mut self, args: &Array) {
        let Ok(rgba) = args.get(5).dyn_into::<Uint8Array>() else {
            return;
        };
        self.cursor = Some(CursorPicture {
            serial: args.get(0).as_f64().unwrap_or(0.0) as u64,
            width: number(args, 1),
            height: number(args, 2),
            hot: (number(args, 3), number(args, 4)),
            rgba: rgba.to_vec(),
            density: number(args, 6).max(1),
        });
        self.cursor_to_gpu();
        self.apply_cursor();
    }
}

impl Page {
    pub(super) fn post_link(&mut self, message: JsValue) {
        match &mut self.link {
            LinkSide::Starting(_, waiting) => waiting.push(message),
            LinkSide::Worker(worker) => {
                let _ = worker.post_message(&message);
            }
            LinkSide::Page(conn) => {
                let conn = Rc::clone(conn);
                bridge::soon(move || link::handle(&conn, &message));
            }
        }
    }
}
