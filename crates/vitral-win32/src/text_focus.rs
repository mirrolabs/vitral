// SPDX-License-Identifier: AGPL-3.0-only
//! The text field that has the keyboard, as UI Automation describes it.
//!
//! Browsers, Electron programs, modern Office and UWP or WinUI apps draw
//! their own text cursor and show none to the system ([`crate::caret`]),
//! but they describe their focused element to UI Automation, as screen
//! readers and the touch keyboard of Windows read it.
//!
//! A thread of this module asks UI Automation for the focused element every
//! [`LOOK_EVERY`] while the field is wanted, and [`field`] gives the last
//! answer without waiting. A call to UI Automation goes to the focused
//! element's program and waits on it: a program that does not answer holds
//! this module's thread only, until UI Automation's [`TIMEOUT_MS`], and its
//! answer meanwhile goes stale. The element and its patterns come from one
//! cached request, which makes a single call to the program; the text
//! pattern's read-only attribute costs two more, made only when the value
//! pattern does not decide ([`Element::asks_text`]).
//!
//! No input from a peer reaches these calls: the element is the one the
//! user focused on this computer.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows::core::{Interface, Result, GUID};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Variant::{VariantClear, VariantToBoolean, VARIANT};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationCacheRequest,
    IUIAutomationElement, IUIAutomationTextEditPattern, IUIAutomationTextPattern,
    IUIAutomationValuePattern, UIA_BoundingRectanglePropertyId, UIA_ButtonControlTypeId,
    UIA_CheckBoxControlTypeId, UIA_ControlTypePropertyId, UIA_DocumentControlTypeId,
    UIA_EditControlTypeId, UIA_HasKeyboardFocusPropertyId, UIA_HyperlinkControlTypeId,
    UIA_IsEnabledPropertyId, UIA_IsKeyboardFocusablePropertyId, UIA_IsReadOnlyAttributeId,
    UIA_ListItemControlTypeId, UIA_MenuItemControlTypeId, UIA_ProgressBarControlTypeId,
    UIA_RadioButtonControlTypeId, UIA_ScrollBarControlTypeId, UIA_SliderControlTypeId,
    UIA_TabItemControlTypeId, UIA_TextEditPatternId, UIA_TextPatternId, UIA_TreeItemControlTypeId,
    UIA_ValueIsReadOnlyPropertyId, UIA_ValuePatternId, UIA_CONTROLTYPE_ID, UIA_PATTERN_ID,
    UIA_PROPERTY_ID,
};

use crate::text_field::{typed_into, Element, Kind, Says};
use crate::window_place::Edges;

/// How often the focused element is looked at while the field is wanted.
///
/// A device asks about three times a second; looking more often keeps the
/// answer it gets recent. One cached request costs well under a millisecond
/// with a program that answers.
pub const LOOK_EVERY: Duration = Duration::from_millis(100);
/// How long the field is looked at once [`field`] was last called.
const WANTED_FOR: Duration = Duration::from_secs(2);
/// The age past which an answer is stale: the thread waits on a program
/// that does not answer, or has just been woken.
const FRESH_FOR: Duration = Duration::from_secs(1);
/// How long, in milliseconds, UI Automation waits for a program, both to
/// connect to it and for one request.
///
/// The system's defaults are several seconds; a hung program then holds
/// the thread no longer than one stale answer lasts.
pub const TIMEOUT_MS: u32 = 1000;

/// The properties one look reads from the focused element.
const PROPERTIES: [UIA_PROPERTY_ID; 6] = [
    UIA_ControlTypePropertyId,
    UIA_IsEnabledPropertyId,
    UIA_HasKeyboardFocusPropertyId,
    UIA_IsKeyboardFocusablePropertyId,
    UIA_BoundingRectanglePropertyId,
    UIA_ValueIsReadOnlyPropertyId,
];
/// The patterns one look reads from the focused element.
const PATTERNS: [UIA_PATTERN_ID; 3] =
    [UIA_ValuePatternId, UIA_TextPatternId, UIA_TextEditPatternId];
/// The control types of controls clicked or chosen rather than typed into.
const NOT_TYPED: [UIA_CONTROLTYPE_ID; 11] = [
    UIA_ButtonControlTypeId,
    UIA_CheckBoxControlTypeId,
    UIA_RadioButtonControlTypeId,
    UIA_HyperlinkControlTypeId,
    UIA_MenuItemControlTypeId,
    UIA_ListItemControlTypeId,
    UIA_TreeItemControlTypeId,
    UIA_TabItemControlTypeId,
    UIA_SliderControlTypeId,
    UIA_ScrollBarControlTypeId,
    UIA_ProgressBarControlTypeId,
];

/// The rectangle of the text field that has the keyboard, in the desktop's
/// physical pixels when the program is aware of each monitor's scale.
///
/// Returns the last answer of this module's thread, without waiting, and
/// keeps the thread looking for two seconds. Returns `None` when the
/// focused element takes no typed text ([`typed_into`]), when UI Automation
/// failed or did not start, and when the answer is stale: the first call,
/// one after a pause, and one while the focused program does not answer.
pub fn field() -> Option<Edges> {
    static WATCH: OnceLock<Option<Arc<Watch>>> = OnceLock::new();
    let watch = WATCH.get_or_init(Watch::start).as_ref()?;
    let now = Instant::now();
    let mut state = watch.lock();
    let idle = !state.wanted(now);
    state.wanted_until = Some(now + WANTED_FOR);
    let seen = state
        .seen
        .filter(|(at, _)| now.saturating_duration_since(*at) < FRESH_FOR);
    drop(state);
    if idle {
        watch.wake.notify_all();
    }
    seen.and_then(|(_, field)| field)
}

#[derive(Default)]
struct State {
    wanted_until: Option<Instant>,
    /// When the thread last looked, and the field it found.
    seen: Option<(Instant, Option<Edges>)>,
}

impl State {
    fn wanted(&self, now: Instant) -> bool {
        self.wanted_until.is_some_and(|until| now < until)
    }
}

/// What [`field`] and this module's thread share.
#[derive(Default)]
struct Watch {
    state: Mutex<State>,
    wake: Condvar,
}

impl Watch {
    /// Starts the thread that looks; `None` if it could not start.
    fn start() -> Option<Arc<Self>> {
        let watch = Arc::new(Self::default());
        let looked = Arc::clone(&watch);
        let started = thread::Builder::new()
            .name("text focus".into())
            .spawn(move || looked.run());
        match started {
            Ok(_) => Some(watch),
            Err(e) => {
                eprintln!("the text focus is not looked at: {e}");
                None
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Looks every [`LOOK_EVERY`] while the field is wanted, and waits for
    /// [`field`] otherwise. Returns only if UI Automation does not start.
    fn run(&self) {
        let automation = match Automation::new() {
            Ok(automation) => automation,
            Err(e) => {
                eprintln!(
                    "UI Automation did not start, only the text cursor shows a text field: {e}"
                );
                return;
            }
        };
        loop {
            let mut state = self.lock();
            while !state.wanted(Instant::now()) {
                state = self
                    .wake
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            drop(state);
            let found = automation.field();
            self.lock().seen = Some((Instant::now(), found));
            thread::sleep(LOOK_EVERY);
        }
    }
}

/// UI Automation, made once on this module's thread, and the cached
/// request one look makes.
struct Automation {
    ui: IUIAutomation,
    request: IUIAutomationCacheRequest,
}

impl Automation {
    /// Joins the thread to COM's multithreaded apartment, which needs no
    /// message loop, and makes UI Automation with its timeouts and request.
    fn new() -> Result<Self> {
        // SAFETY: no reserved pointer; this thread is the module's own and
        // joins once, for its whole life.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        let ui: IUIAutomation = create(&CUIAutomation8).or_else(|_| create(&CUIAutomation))?;
        // Windows 8 and later have the timeouts; Windows 7 waits its default.
        if let Ok(ui) = ui.cast::<IUIAutomation2>() {
            // SAFETY: the timeout is a value; the object is this thread's own.
            let _ = unsafe { ui.SetConnectionTimeout(TIMEOUT_MS) };
            // SAFETY: as above.
            let _ = unsafe { ui.SetTransactionTimeout(TIMEOUT_MS) };
        }
        // SAFETY: the request comes back owned, released when dropped.
        let request = unsafe { ui.CreateCacheRequest() }?;
        for property in PROPERTIES {
            // SAFETY: the identifier is one of UI Automation's own.
            unsafe { request.AddProperty(property) }?;
        }
        for pattern in PATTERNS {
            // SAFETY: the identifier is one of UI Automation's own.
            unsafe { request.AddPattern(pattern) }?;
        }
        Ok(Self { ui, request })
    }

    /// The rectangle of the focused element, if text typed now goes into
    /// it; `None` if it does not, or UI Automation failed or timed out.
    fn field(&self) -> Option<Edges> {
        // SAFETY: the request is this thread's own; the element comes back
        // owned, with its cached properties, and is released when dropped.
        let element = unsafe { self.ui.GetFocusedElementBuildCache(&self.request) }.ok()?;
        // SAFETY: a cached property, read without calling the program.
        let kind = kind(unsafe { element.CachedControlType() }.ok()?);
        // SAFETY: as above.
        let enabled = unsafe { element.CachedIsEnabled() }.ok()?.as_bool();
        // SAFETY: as above.
        let keyboard_focus = unsafe { element.CachedHasKeyboardFocus() }.ok()?.as_bool();
        // SAFETY: as above.
        let keyboard_focusable = unsafe { element.CachedIsKeyboardFocusable() }
            .ok()?
            .as_bool();
        let mut seen = Element {
            kind,
            enabled,
            keyboard_focus,
            keyboard_focusable,
            value: value_says(&element),
            text: Says::Missing,
        };
        if seen.asks_text() {
            seen.text = text_says(&element);
        }
        if !typed_into(&seen) {
            return None;
        }
        // SAFETY: a cached property, read without calling the program.
        let r = unsafe { element.CachedBoundingRectangle() }.ok()?;
        Some((r.left, r.top, r.right, r.bottom))
    }
}

/// UI Automation's object of `class`, in this process.
fn create(class: &GUID) -> Result<IUIAutomation> {
    // SAFETY: `class` is one of UI Automation's own classes and the
    // interface asked is the one it implements; no outer object.
    unsafe { CoCreateInstance(class, None, CLSCTX_INPROC_SERVER) }
}

/// The kind of control of the control type `id`.
fn kind(id: UIA_CONTROLTYPE_ID) -> Kind {
    if id == UIA_EditControlTypeId {
        Kind::Edit
    } else if id == UIA_DocumentControlTypeId {
        Kind::Document
    } else if NOT_TYPED.contains(&id) {
        Kind::NotTyped
    } else {
        Kind::Other
    }
}

/// What the cached value pattern of `element` says.
fn value_says(element: &IUIAutomationElement) -> Says {
    // SAFETY: the pattern was cached with the element; one the element does
    // not support is an error. The pattern comes back owned.
    let value =
        unsafe { element.GetCachedPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) };
    let Ok(value) = value else {
        return Says::Missing;
    };
    // SAFETY: a cached property, read without calling the program.
    match unsafe { value.CachedIsReadOnly() } {
        Ok(read_only) if read_only.as_bool() => Says::ReadOnly,
        Ok(_) => Says::Writable,
        Err(_) => Says::Unsure,
    }
}

/// What the text pattern of `element` says of its whole document: two
/// calls to the element's program, each within [`TIMEOUT_MS`].
fn text_says(element: &IUIAutomationElement) -> Says {
    // SAFETY: the pattern was cached with the element; one the element does
    // not support is an error. The pattern comes back owned.
    let text = unsafe { element.GetCachedPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) };
    let text = text.or_else(|_| {
        // SAFETY: as above; the text edit pattern extends the text pattern.
        let edit = unsafe {
            element.GetCachedPatternAs::<IUIAutomationTextEditPattern>(UIA_TextEditPatternId)
        };
        edit.map(IUIAutomationTextPattern::from)
    });
    let Ok(text) = text else {
        return Says::Missing;
    };
    // SAFETY: the range comes back owned, released when dropped.
    let Ok(range) = (unsafe { text.DocumentRange() }) else {
        return Says::Unsure;
    };
    // SAFETY: the attribute is one of UI Automation's own; the value comes
    // back owned, and `Variant` clears it.
    let Ok(read_only) = (unsafe { range.GetAttributeValue(UIA_IsReadOnlyAttributeId) }) else {
        return Says::Unsure;
    };
    let read_only = Variant(read_only);
    // SAFETY: `read_only.0` is a variant the call above filled, only read;
    // one that holds no boolean, such as the value UI Automation gives for
    // a mixed or unsupported attribute, is an error.
    match unsafe { VariantToBoolean(&read_only.0) } {
        Ok(read_only) if read_only.as_bool() => Says::ReadOnly,
        Ok(_) => Says::Writable,
        Err(_) => Says::Unsure,
    }
}

/// A variant this module received, cleared when dropped.
///
/// UI Automation gives a mixed or unsupported attribute as an object in
/// the variant, which clearing releases.
struct Variant(VARIANT);

impl Drop for Variant {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a variant a call filled and nothing else holds;
        // clearing releases what it holds and leaves it empty.
        let _ = unsafe { VariantClear(&mut self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_types_are_sorted_into_kinds() {
        assert_eq!(kind(UIA_EditControlTypeId), Kind::Edit);
        assert_eq!(kind(UIA_DocumentControlTypeId), Kind::Document);
        assert_eq!(kind(UIA_ListItemControlTypeId), Kind::NotTyped);
        assert_eq!(kind(UIA_ButtonControlTypeId), Kind::NotTyped);
        let pane = windows::Win32::UI::Accessibility::UIA_PaneControlTypeId;
        assert_eq!(kind(pane), Kind::Other);
    }

    /// UI Automation starts and a look returns, whatever has the keyboard
    /// on the machine that runs the tests.
    #[test]
    fn a_look_returns() {
        let automation = Automation::new().expect("UI Automation starts");
        let started = Instant::now();
        let found = automation.field();
        eprintln!("focused text field: {found:?}");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "within the timeouts"
        );
        assert_eq!(field(), None, "the first answer is not ready yet");
    }
}
