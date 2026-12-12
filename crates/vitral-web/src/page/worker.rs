// SPDX-License-Identifier: AGPL-3.0-only
//! Where the link side runs: in a Web Worker, or in the page itself where
//! the browser has no module workers or the worker does not start.

use std::cell::Cell;

use super::*;

/// How long a running link worker has to answer a wake ping before the page
/// assumes the browser killed or froze it and reloads cleanly.
const WORKER_PING_MS: i32 = 2500;

thread_local! {
    static PINGING: Cell<bool> = const { Cell::new(false) };
    static WORKER_GEN: Cell<u32> = const { Cell::new(0) };
    static DISPLAY_HZ: Cell<f64> = const { Cell::new(0.0) };
}

/// Remembers the measured display refresh rate so a restarted link worker
/// receives it too.
pub(super) fn remember_display_rate(hz: f64) {
    DISPLAY_HZ.with(|r| r.set(hz));
}

#[wasm_bindgen(raw_module = "./sound.js")]
extern "C" {
    /// The port to the page's sound (`www/sound.js`), for the link side.
    #[wasm_bindgen(js_name = soundPort)]
    fn sound_port() -> JsValue;
}

/// The message that hands the link side the port to the page's sound.
fn sound() -> (JsValue, JsValue) {
    let port = sound_port();
    (
        bridge::message(bridge::SOUND, std::slice::from_ref(&port)),
        port,
    )
}

/// A module worker for the link side, if the browser can start one: the one
/// `www/main.js` started as the page began, which loaded its scripts
/// meanwhile, or a new one.
pub(super) fn new_worker(started: Option<Worker>) -> Option<Worker> {
    // A page that starts takes the screen: other tabs hear it first.
    super::tabs::took();
    let worker = match started {
        Some(worker) => worker,
        None => {
            let options = WorkerOptions::new();
            options.set_type(WorkerType::Module);
            // The page's options (`?video=h264`) reach the worker in its
            // address.
            let search = web_sys::window()
                .and_then(|w| w.location().search().ok())
                .unwrap_or_default();
            Worker::new_with_options(&format!("./worker.js{search}"), &options).ok()?
        }
    };
    // The code this page compiled: the worker starts from it, rather than
    // fetch and compile it again.
    let module = bridge::message(bridge::MODULE, &[wasm_bindgen::module()]);
    if worker.post_message(&module).is_err() {
        let _ = worker.post_message(&bridge::message(bridge::MODULE, &[]));
    }
    Some(worker)
}

/// Listens to the worker; falls back to the page if it fails to start.
pub(super) fn attach_worker(page: &Shared, worker: &Worker) {
    let generation = WORKER_GEN.with(|g| {
        let next = g.get().wrapping_add(1);
        g.set(next);
        next
    });
    let on_message = {
        let page = Rc::clone(page);
        Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
            if WORKER_GEN.with(Cell::get) != generation {
                return;
            }
            let message = event.data();
            if bridge::split(&message).is_some_and(|(tag, _)| tag == bridge::READY) {
                worker_ready(&page);
            } else {
                handle(&page, &message);
            }
        })
    };
    let on_error = {
        let page = Rc::clone(page);
        Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
            if WORKER_GEN.with(Cell::get) != generation {
                return;
            }
            let starting = matches!(page.borrow().link, LinkSide::Starting(..));
            if starting {
                start_in_page(&page);
                return;
            }
            let p = page.borrow();
            if let LinkSide::Worker(worker) = &p.link {
                worker.terminate();
                let _ = p.window.location().reload();
            }
        })
    };
    worker.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    worker.set_onerror(Some(on_error.as_ref().unchecked_ref()));
    on_message.forget();
    on_error.forget();
    let give_up = {
        let page = Rc::clone(page);
        Closure::once_into_js(move || {
            if WORKER_GEN.with(Cell::get) != generation {
                return;
            }
            if matches!(page.borrow().link, LinkSide::Starting(..)) {
                start_in_page(&page);
            }
        })
    };
    bridge::set_timeout(give_up.unchecked_ref(), WORKER_WAIT_MS);
}

/// Copies the link side's `START` message with the latest saved trust store
/// and sender certificates from storage so a restarted worker never loses a
/// pairing completed earlier in this session.
fn fresh_start(p: &Page) -> JsValue {
    let Some(array) = p.start.dyn_ref::<Array>() else {
        return p.start.clone();
    };
    let copy = array.slice(0, array.length());
    let trust = p
        .storage
        .as_ref()
        .and_then(|s| s.get_item(TRUSTED_KEY).ok().flatten())
        .unwrap_or_default();
    let sender = sender_named(&p.window.location(), p.storage.as_ref());
    if copy.length() > 5 {
        copy.set(3, trust.into());
        copy.set(5, sender.into());
    }
    copy.into()
}

fn worker_ready(page: &Shared) {
    let mut p = page.borrow_mut();
    if !matches!(p.link, LinkSide::Starting(Some(_), _)) {
        return;
    }
    let LinkSide::Starting(Some(worker), waiting) =
        std::mem::replace(&mut p.link, LinkSide::Starting(None, Vec::new()))
    else {
        return;
    };
    let _ = worker.post_message(&fresh_start(&p));
    let (message, port) = sound();
    let _ = worker.post_message_with_transfer(&message, &Array::of1(&port));
    let hz = DISPLAY_HZ.with(Cell::get);
    if hz > 0.0 {
        let _ = worker.post_message(&bridge::message(bridge::DISPLAY_RATE, &[hz.into()]));
    }
    if let Some(state) = super::hooks::local_network_state() {
        let _ = worker.post_message(&bridge::message(bridge::LOCAL_NETWORK, &[state.into()]));
    }
    for message in waiting {
        let _ = worker.post_message(&message);
    }
    p.link = LinkSide::Worker(worker);
    p.told_local = None;
    p.apply_cursor();
}

/// Terminates a wedged link worker and starts a fresh one in place,
/// preserving the page's canvas, GPU surface, and `AudioContext`.
pub(super) fn restart_worker(page: &Shared) {
    let fresh = {
        let mut p = page.borrow_mut();
        if !matches!(p.link, LinkSide::Worker(_)) {
            return;
        }
        let LinkSide::Worker(old) =
            std::mem::replace(&mut p.link, LinkSide::Starting(None, Vec::new()))
        else {
            return;
        };
        old.terminate();
        PINGING.with(|f| f.set(false));
        p.queries.clear();
        p.told_local = None;
        let fresh = new_worker(None);
        p.link = LinkSide::Starting(fresh.clone(), Vec::new());
        fresh
    };
    match fresh {
        Some(worker) => attach_worker(page, &worker),
        None => start_in_page(page),
    }
}

/// Runs the link side in the page.
pub(super) fn start_in_page(page: &Shared) {
    let post: Post = {
        let page = Rc::clone(page);
        Rc::new(move |message: JsValue, _| {
            let page = Rc::clone(&page);
            bridge::soon(move || handle(&page, &message));
        })
    };
    let mut p = page.borrow_mut();
    if let LinkSide::Starting(Some(worker), _) = &p.link {
        worker.terminate();
    }
    let start = fresh_start(&p);
    let args = bridge::split(&start).map(|(_, a)| a).unwrap_or_default();
    let Some(conn) = link::start_from(post, &args) else {
        let failed = p.texts.failed;
        p.show(failed, None);
        return;
    };
    let mut waiting = match std::mem::replace(&mut p.link, LinkSide::Page(Rc::clone(&conn))) {
        LinkSide::Starting(_, waiting) => waiting,
        _ => Vec::new(),
    };
    waiting.push(sound().0);
    for message in waiting {
        let conn = Rc::clone(&conn);
        bridge::soon(move || link::handle(&conn, &message));
    }
}

/// Pings a running link worker after wake or network recovery; if the browser
/// froze or killed the worker while hidden, reloads the page so it reconnects
/// using the saved sender address.
pub(super) fn check_alive(page: &Shared) {
    if PINGING.with(Cell::get) {
        return;
    }
    let generation = WORKER_GEN.with(Cell::get);
    let answered = Rc::new(Cell::new(false));
    let id = {
        let mut p = page.borrow_mut();
        if !matches!(p.link, LinkSide::Worker(_)) {
            return;
        }
        PINGING.with(|f| f.set(true));
        let id = p.next_query;
        p.next_query += 1;
        let flag = Rc::clone(&answered);
        let resolve: js_sys::Function = Closure::once_into_js(move |_: JsValue| {
            flag.set(true);
            PINGING.with(|f| f.set(false));
        })
        .unchecked_into();
        p.queries.insert(id, resolve);
        p.post_link(bridge::message(
            bridge::QUERY,
            &[id.into(), "via".into(), JsValue::NULL],
        ));
        id
    };
    let page = Rc::clone(page);
    let timeout = Closure::once_into_js(move || {
        if answered.get() || WORKER_GEN.with(Cell::get) != generation {
            return;
        }
        PINGING.with(|f| f.set(false));
        let mut p = page.borrow_mut();
        p.queries.remove(&id);
        if p.document.hidden() {
            return;
        }
        if let LinkSide::Worker(worker) = &p.link {
            worker.terminate();
            let _ = p.window.location().reload();
        }
    });
    bridge::set_timeout(timeout.unchecked_ref(), WORKER_PING_MS);
}
