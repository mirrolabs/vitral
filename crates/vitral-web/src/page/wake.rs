// SPDX-License-Identifier: AGPL-3.0-only
//! Reconnecting cleanly when a mobile or sleeping browser tab wakes up,
//! returns from back-forward cache, unfreezes, or regains network access;
//! and trying again, by itself, a computer the page lost
//! ([`crate::recovery::retry_lost_after`]).

use std::cell::Cell;

use super::input::listen;
use super::{Page, Shared};
use crate::bridge;

/// Ignore back-to-back wake signals fired together (for example `resume` and
/// `visibilitychange`) within this window.
const RESUME_DEBOUNCE_MS: f64 = 500.0;

thread_local! {
    static LAST_RESUME: Cell<f64> = const { Cell::new(-1e9) };
    /// The retry of a lost computer planned last: an older one is moot.
    static LOST_RETRY: Cell<u32> = const { Cell::new(0) };
}

/// Tries the lost computer again in `wait` milliseconds, if the page is
/// still seen and the computer still lost then; a page hidden meanwhile
/// tries again when it is seen ([`Page::on_visibility`]).
pub(super) fn retry_lost_later(wait: i32) {
    let generation = LOST_RETRY.with(|g| {
        let next = g.get().wrapping_add(1);
        g.set(next);
        next
    });
    let retry = wasm_bindgen::closure::Closure::once_into_js(move || {
        if LOST_RETRY.with(Cell::get) != generation {
            return;
        }
        if let Some(page) = super::running() {
            let mut p = page.borrow_mut();
            if p.recovery.is_lost() && !p.document.hidden() {
                p.retry_lost();
            }
        }
    });
    bridge::set_timeout(wasm_bindgen::JsCast::unchecked_ref(&retry), wait);
}

/// Attaches visibility, page-lifecycle, and network recovery listeners.
pub(super) fn attach(page: &Shared) -> Result<(), wasm_bindgen::JsValue> {
    let (document, window): (web_sys::EventTarget, web_sys::EventTarget) = {
        let p = page.borrow();
        (p.document.clone().into(), p.window.clone().into())
    };
    listen(&document, "visibilitychange", page, Page::on_visibility)?;
    listen(&document, "resume", page, Page::on_lifecycle_resume)?;
    listen(&window, "online", page, Page::on_online)?;
    listen(&window, "offline", page, Page::on_offline)?;
    listen(&window, "pageshow", page, Page::on_pageshow)?;
    Ok(())
}

impl Page {
    /// A page seen again after [`RESUME_AFTER_MS`] hidden, as a phone that
    /// slept, links again at once: its link may have died without a word,
    /// which the browser would notice only much later. A page seen again
    /// also asks again to keep the screen on.
    fn on_visibility(&mut self, _: web_sys::Event) {
        let now = js_sys::Date::now();
        if self.document.hidden() {
            self.hidden_at = Some(now);
            // Hidden, the page presents nothing: the link goes on.
            self.pictures_shown();
        } else {
            if self.output.is_some() {
                self.awake.keep(&self.window);
            }
            // The tab the user looks at has the screen.
            if super::tabs::lost_to_tab() {
                self.take_back_from_tab();
                return;
            }
            let hidden_at = self.hidden_at.take();
            if self.fresh_page_instead() {
                return;
            }
            // A computer lost while hidden, or before, is tried at once.
            if self.recovery.is_lost() {
                self.retry_lost();
                return;
            }
            let Some(at) = hidden_at else {
                return;
            };
            if self.recovery.should_resume_on_visible(now - at) {
                self.resume_link(now);
            }
        }
    }

    /// Takes the screen back from the tab of this browser that took it: when
    /// this page is seen again, or when that tab closed ([`super::tabs`]).
    pub(super) fn take_back_from_tab(&mut self) {
        self.hidden_at = None;
        super::tabs::took();
        self.post_link(bridge::message(bridge::TAKE_BACK, &[]));
        self.show(self.texts.waiting, None);
        check_worker_soon();
    }

    fn on_online(&mut self, _: web_sys::Event) {
        if self.document.hidden() || self.fresh_page_instead() {
            return;
        }
        if self.recovery.is_lost() {
            self.retry_lost();
            return;
        }
        self.resume_link(js_sys::Date::now());
    }

    /// Tries the lost computer again, as the reconnect button does: the
    /// link connects again, and a link worker the browser froze is
    /// replaced. A page that has looked for the computer a while keeps
    /// saying what to check meanwhile.
    fn retry_lost(&mut self) {
        self.recovery.retry();
        self.post_link(bridge::message(bridge::TAKE_BACK, &[]));
        // No longer lost: the link tries again.
        let _ = self.overlay.remove_attribute("data-status");
        if self.recovery.help_due(js_sys::Date::now()) {
            self.show_help();
        } else {
            let waiting = self.texts.waiting;
            self.show(waiting, None);
        }
        check_worker_soon();
    }

    /// Starts again as a new page, if the page is seen, does not show the
    /// screen, was not stopped on purpose, and the browser would hold its
    /// next session back a while ([`crate::throttle`]): Chrome counts the
    /// sessions that failed against the page that opened them, and a new
    /// page links at once. True if it does.
    pub(super) fn fresh_page_instead(&mut self) -> bool {
        if self.document.hidden()
            || self.recovery.is_connected()
            || self.recovery.is_intentionally_stopped()
            || !self.throttle.fresh_page(js_sys::Date::now())
        {
            return false;
        }
        self.window.location().reload().is_ok()
    }

    fn on_offline(&mut self, _: web_sys::Event) {
        if !self.recovery.is_intentionally_stopped() {
            self.post_link(bridge::message(
                bridge::HANG_UP,
                &[crate::status::LOST.into()],
            ));
        }
    }

    fn on_pageshow(&mut self, e: web_sys::Event) {
        let persisted = js_sys::Reflect::get(&e, &"persisted".into())
            .ok()
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if persisted {
            self.hidden_at = None;
            if self.output.is_some() {
                self.awake.keep(&self.window);
            }
            self.resume_link(js_sys::Date::now());
        }
    }

    fn on_lifecycle_resume(&mut self, _: web_sys::Event) {
        self.hidden_at = None;
        if self.output.is_some() {
            self.awake.keep(&self.window);
        }
        self.resume_link(js_sys::Date::now());
    }

    fn resume_link(&mut self, now: f64) {
        if self.fresh_page_instead() {
            return;
        }
        let recent = LAST_RESUME.with(|t| {
            if now - t.get() < RESUME_DEBOUNCE_MS {
                true
            } else {
                t.set(now);
                false
            }
        });
        if recent {
            return;
        }
        self.post_link(bridge::message(bridge::RESUME, &[]));
        check_worker_soon();
    }
}

pub(super) fn check_worker_soon() {
    bridge::soon(|| {
        if let Some(page) = super::running() {
            super::worker::check_alive(&page);
        }
    });
}
