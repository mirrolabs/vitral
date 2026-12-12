// SPDX-License-Identifier: AGPL-3.0-only
//! The overlay over the screen: connecting, the pairing code, why the link
//! closed, and the button that connects again.

use std::cell::Cell;

use super::*;
use crate::recovery::Action;
use crate::status;

const SVG_NS: &str = "http://www.w3.org/2000/svg";
const REVEAL_MS: i32 = 260;

const LOGO_BLUE: [(u8, u8); 13] = [
    (0, 0),
    (1, 0),
    (0, 1),
    (1, 1),
    (1, 2),
    (2, 2),
    (1, 3),
    (2, 3),
    (2, 4),
    (3, 4),
    (2, 5),
    (3, 5),
    (3, 6),
];
const LOGO_WHITE: [(u8, u8); 10] = [
    (5, 0),
    (6, 0),
    (5, 1),
    (6, 1),
    (4, 2),
    (5, 2),
    (4, 3),
    (5, 3),
    (4, 4),
    (4, 5),
];

thread_local! {
    /// Generation counter preventing an older dissolve timer from hiding a
    /// newly shown overlay (e.g. a quick disconnect right after connect).
    static OVERLAY_GEN: Cell<u32> = const { Cell::new(0) };
}

fn next_gen() -> u32 {
    OVERLAY_GEN.with(|g| {
        let next = g.get().wrapping_add(1);
        g.set(next);
        next
    })
}

impl Page {
    /// Shows a status: `what` is empty to hide the overlay, `code` for the
    /// pairing code in `detail`, `failed` with the reason in `detail`. The
    /// overlay keeps the last status in `data-status`, for tests: the same
    /// words and button may say either.
    pub(super) fn on_show(&mut self, what: &str, detail: &str) {
        let _ = self.overlay.set_attribute("data-status", what);
        let mut lna_blocked = false;
        match what {
            status::HIDE => self.show("", None),
            status::CODE => self.show(self.texts.code_hint, Some(detail)),
            status::FAILED => self.show(&format!("{}: {detail}", self.texts.failed), None),
            status::STOPPED => {
                self.show(self.texts.stopped, None);
                self.add_reconnect(self.texts.connect_again);
            }
            status::LOST => {
                self.show(self.texts.lost, None);
                self.add_reconnect(self.texts.connect_again);
            }
            status::PREPARING => self.show(self.texts.preparing, None),
            // Another tab of this browser has it: this one takes it back
            // when it is seen again (`tabs`), or at once with the button.
            status::REPLACED if tabs::lost() => {
                self.show(self.texts.replaced_by_tab, None);
                self.add_reconnect(self.texts.use_here);
            }
            status::REPLACED => {
                self.show(self.texts.replaced, None);
                self.add_reconnect(self.texts.take_back);
            }
            status::UNPAIRED => {
                self.show(self.texts.unpaired, None);
                self.add_reconnect(self.texts.new_code);
            }
            status::ENDED => {
                self.show(self.texts.ended, None);
                self.add_reconnect(self.texts.connect_again);
            }
            _ if local_network("denied") => {
                lna_blocked = true;
                let text = if on_phone() {
                    self.texts.network_refused_phone
                } else {
                    self.texts.network_refused
                };
                self.show(text, None);
                self.add_computer_page();
            }
            _ if local_network("prompt") => {
                lna_blocked = true;
                self.show(self.texts.network_ask, None);
                self.add_computer_page();
            }
            status::UNREACHED => self.show(self.texts.unreached, None),
            _ => self.show(self.texts.disconnected, None),
        }
        let shown = if lna_blocked { status::STOPPED } else { what };
        let offline = matches!(shown, status::UNREACHED | status::DISCONNECTED)
            && !self.window.navigator().on_line();
        // Only hosted HTTPS pages use WebTransport and serve worker.js
        // independently of the sender. Sender-served HTTP pages share their
        // origin with the sender, so respawning the worker while the sender is
        // unreachable fails to fetch worker.js and downgrades to the main thread.
        let hosted = self.window.location().protocol().ok().as_deref() == Some("https:");
        let action = if offline {
            Action::GiveUp
        } else {
            self.recovery.on_show(
                shown,
                !self.document.hidden(),
                hosted && matches!(self.link, LinkSide::Worker(_)),
            )
        };
        match action {
            Action::None => {}
            Action::RestartWorker => {
                bridge::soon(|| {
                    if let Some(page) = running() {
                        worker::restart_worker(&page);
                    }
                });
            }
            Action::GiveUp => {
                self.post_link(bridge::message(bridge::HANG_UP, &[status::LOST.into()]));
            }
            Action::RetryLost(wait) => super::wake::retry_lost_later(wait),
        }
        if !lna_blocked
            && matches!(
                what,
                status::UNREACHED | status::DISCONNECTED | status::LOST
            )
        {
            let now = js_sys::Date::now();
            self.recovery.searching(now);
            self.help_when_due(now);
        }
    }

    /// Once the page has looked for the computer a while
    /// ([`crate::recovery::HELP_AFTER_MS`]), it says what to check and offers
    /// to connect again, while its link keeps trying; until then, it plans
    /// to.
    fn help_when_due(&mut self, now: f64) {
        let Some(wait) = self.recovery.help_in(now) else {
            return;
        };
        if wait <= 0.0 {
            self.show_help();
            return;
        }
        let due = Closure::once_into_js(|| {
            if let Some(page) = running() {
                let mut p = page.borrow_mut();
                if p.recovery.help_due(js_sys::Date::now()) {
                    p.show_help();
                }
            }
        });
        bridge::set_timeout(due.unchecked_ref(), wait.ceil() as i32);
    }

    /// Says what to check, with the button that connects again; kept as it
    /// is if shown already.
    pub(super) fn show_help(&mut self) {
        let said = self
            .overlay
            .query_selector(".status")
            .ok()
            .flatten()
            .and_then(|status| status.text_content())
            .is_some_and(|text| text == self.texts.not_found);
        if said {
            return;
        }
        self.show(self.texts.not_found, None);
        self.add_reconnect(self.texts.connect_again);
    }

    /// A link under the message to the page the computer serves itself, for
    /// when the browser does not let this page reach the local network: that
    /// page is on the local network already, so the browser does not ask.
    fn add_computer_page(&self) {
        let storage = web_sys::window().and_then(|w| w.local_storage().ok().flatten());
        let Some(href) = web_sys::window()
            .map(|w| sender_named(&w.location(), storage.as_ref()))
            .and_then(|fragment| crate::convert::sender_page(&fragment))
        else {
            return;
        };
        let Ok(link) = self.document.create_element("a") else {
            return;
        };
        link.set_class_name("take-back");
        let _ = link.set_attribute("href", &href);
        link.set_text_content(Some(self.texts.open_computer));
        let _ = self.overlay.append_child(&link);
    }

    /// Shows `text` over the canvas, with a pairing code if given; an empty
    /// text hides the overlay.
    /// A button under the message that connects again: to take the screen
    /// back from another device, for a new pairing code, or after the user
    /// disconnected.
    ///
    /// The button is the overlay's one button: while a `.take-back` shows,
    /// `www/scan.js` hides its own button and adds a quiet link to the
    /// scanner under this one.
    fn add_reconnect(&self, label: &str) {
        let Ok(button) = self.document.create_element("button") else {
            return;
        };
        button.set_class_name("take-back");
        button.set_text_content(Some(label));
        let on_click = Closure::<dyn FnMut()>::new(|| {
            if let Some(page) = running() {
                let mut p = page.borrow_mut();
                tabs::took();
                p.recovery.search_again();
                // A page whose sessions the browser holds back links
                // sooner as a new page.
                if p.fresh_page_instead() {
                    return;
                }
                p.recovery.retry();
                p.post_link(bridge::message(bridge::TAKE_BACK, &[]));
                let waiting = p.texts.waiting;
                p.show(waiting, None);
                // A link worker the browser froze while the page was
                // hidden takes no message: the page starts again instead.
                super::wake::check_worker_soon();
            }
        });
        let _ = button.add_event_listener_with_callback("click", on_click.as_ref().unchecked_ref());
        // The button lives until the overlay is next redrawn.
        on_click.forget();
        let _ = self.overlay.append_child(&button);
    }

    pub(super) fn start_reveal(&mut self) {
        let style = self.overlay.style();
        let hidden = style.get_property_value("display").ok().as_deref() == Some("none");
        let revealing = self.overlay.class_name().contains("revealing");
        if hidden || revealing {
            return;
        }
        let gen = next_gen();
        self.overlay.set_class_name("revealing");
        let overlay = self.overlay.clone();
        let finish = Closure::once_into_js(move || {
            if OVERLAY_GEN.with(Cell::get) == gen {
                let _ = overlay.style().set_property("display", "none");
                overlay.set_class_name("");
            }
        });
        bridge::set_timeout(finish.unchecked_ref(), REVEAL_MS);
    }

    pub(super) fn show(&mut self, text: &str, code: Option<&str>) {
        let style = self.overlay.style();
        let revealing = self.overlay.class_name().contains("revealing");
        if text.is_empty() {
            let hidden = style.get_property_value("display").ok().as_deref() == Some("none");
            if hidden || revealing {
                self.pending_reveal = false;
                return;
            }
            if matches!(self.drawing, Drawing::Gl(_)) {
                self.pending_reveal = true;
                self.schedule_present();
            } else {
                self.start_reveal();
            }
            return;
        }
        self.pending_reveal = false;
        let loading = code.is_none()
            && (text == self.texts.waiting
                || text == self.texts.preparing
                || text == self.texts.disconnected
                || text == self.texts.unreached);
        // When updating caption between connecting and preparing while the boot
        // overlay is already displayed, update text in-place so the prism wave
        // and rail animation continue without resetting.
        let already_loading = loading
            && style.get_property_value("display").ok().as_deref() != Some("none")
            && !revealing
            && self
                .overlay
                .query_selector(".rail")
                .ok()
                .flatten()
                .is_some()
            && self
                .overlay
                .query_selector(".take-back")
                .ok()
                .flatten()
                .is_none();
        if already_loading {
            if let Ok(Some(status)) = self.overlay.query_selector(".status") {
                status.set_text_content(Some(text));
                return;
            }
        }
        let _ = next_gen();
        self.overlay
            .set_class_name(if loading { "loading" } else { "" });
        let _ = style.set_property("display", "flex");
        self.overlay.set_inner_html("");
        let add = |tag: &str, class: &str, content: &str| {
            if let Ok(el) = self.document.create_element(tag) {
                el.set_class_name(class);
                if !content.is_empty() {
                    el.set_text_content(Some(content));
                }
                let _ = self.overlay.append_child(&el);
            }
        };
        add("div", "halo", "");
        if let Some(mark) = build_logo(&self.document, code.is_some() || !loading) {
            let _ = self.overlay.append_child(&mark);
        }
        match code {
            Some(code) => {
                let (a, b) = code.split_at(code.len().min(3));
                add("p", "code", &format!("{a} {b}"));
                add("p", "hint", text);
            }
            None => {
                if loading {
                    add("div", "rail", "");
                }
                add("p", "status", text);
            }
        }
    }
}

/// Builds the unframed 7x7 pixel-block Vitral "V" SVG with per-row prism
/// animation delays (`--d`) matching the brand mark.
fn build_logo(document: &Document, compact: bool) -> Option<web_sys::Element> {
    let svg = document.create_element_ns(Some(SVG_NS), "svg").ok()?;
    let class = if compact { "v-mark compact" } else { "v-mark" };
    let _ = svg.set_attribute("class", class);
    let _ = svg.set_attribute("viewBox", "0 0 70 70");
    let _ = svg.set_attribute("aria-hidden", "true");
    let push = |x: u8, y: u8, fill: &str, delay_ms: u32| {
        if let Ok(rect) = document.create_element_ns(Some(SVG_NS), "rect") {
            let _ = rect.set_attribute("x", &format!("{}.9", u32::from(x) * 10));
            let _ = rect.set_attribute("y", &format!("{}.9", u32::from(y) * 10));
            let _ = rect.set_attribute("width", "8.2");
            let _ = rect.set_attribute("height", "8.2");
            let _ = rect.set_attribute("rx", "1.6");
            let _ = rect.set_attribute("fill", fill);
            let _ = rect.set_attribute("style", &format!("--d:{delay_ms}ms"));
            let _ = svg.append_child(&rect);
        }
    };
    for &(x, y) in &LOGO_BLUE {
        push(x, y, "#5ea2ff", u32::from(y) * 85);
    }
    for &(x, y) in &LOGO_WHITE {
        push(x, y, "#f5f7fa", (6 + (6 - u32::from(y))) * 85);
    }
    Some(svg)
}

/// True if the browser's answer to whether this page may reach devices on
/// the local network is `state`: "denied" once refused, "prompt" while it
/// asks (www/main.js tells it, [`super::hooks::local_network`]).
fn local_network(state: &str) -> bool {
    super::hooks::local_network_state().is_some_and(|answer| answer == state)
}

/// True on a phone or tablet, whose browser keeps its settings in its menu
/// rather than beside the address.
fn on_phone() -> bool {
    web_sys::window()
        .and_then(|w| w.navigator().user_agent().ok())
        .is_some_and(|ua| crate::convert::is_phone(&ua))
}
