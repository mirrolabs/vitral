// SPDX-License-Identifier: AGPL-3.0-only
//! Whether GStreamer can make each encoder element, found out once per process.
//!
//! GStreamer lists the elements of its registry, a cache of what each plugin
//! held when it was last scanned. A plugin that no longer loads stays listed
//! until its file changes. NVIDIA's encoders are such a case after the driver
//! is updated without a restart: its library and the kernel's module then
//! differ in version, and the `nvcodec` plugin registers no element. Such an
//! element is found, but cannot be made, and a pipeline that names it fails
//! with `GStreamer-CRITICAL` messages. An encoder counts only once one of its
//! elements has been made. The answer is kept for the process, so that the
//! receivers that connect later do not try a broken element again.

use std::sync::Mutex;

use gstreamer as gst;

/// The elements tried so far, and whether each could be made.
type Tried = Mutex<Vec<(&'static str, bool)>>;

static MADE: Tried = Mutex::new(Vec::new());

/// True if GStreamer can make `element` here: its plugin loads and the
/// element is created. GStreamer must be initialized.
pub(super) fn usable(element: &'static str) -> bool {
    remembered(&MADE, element, |name| {
        gst::ElementFactory::make(name).build().is_ok()
    })
}

/// True if the registry lists `element` but GStreamer cannot make it: its
/// plugin does not load any more.
pub(super) fn broken(element: &'static str) -> bool {
    gst::ElementFactory::find(element).is_some() && !usable(element)
}

/// Remembers that a pipeline naming `element` could not be built: the
/// element is not tried again in this process. A pipeline fails to build
/// only for what the element is, never for a setting or a busy GPU, which
/// fail later, when it starts.
pub(super) fn failed(element: &'static str) {
    forget_as_made(&MADE, element);
}

/// What `tried` holds for `element`, or else what `make` says of it, then
/// kept in `tried`.
fn remembered(tried: &Tried, element: &'static str, make: impl FnOnce(&str) -> bool) -> bool {
    let mut tried = lock(tried);
    if let Some(&(_, made)) = tried.iter().find(|(e, _)| *e == element) {
        return made;
    }
    let made = make(element);
    tried.push((element, made));
    made
}

/// Has `tried` hold that `element` cannot be made.
fn forget_as_made(tried: &Tried, element: &'static str) {
    let mut tried = lock(tried);
    tried.retain(|(e, _)| *e != element);
    tried.push((element, false));
}

fn lock(tried: &Tried) -> std::sync::MutexGuard<'_, Vec<(&'static str, bool)>> {
    tried.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn an_element_is_tried_once_per_process() {
        let tried = Tried::default();
        let calls = Cell::new(0);
        let make = |ok: bool| {
            let calls = &calls;
            move |_: &str| {
                calls.set(calls.get() + 1);
                ok
            }
        };
        assert!(!remembered(&tried, "nvh264enc", make(false)));
        assert!(!remembered(&tried, "nvh264enc", make(true)));
        assert!(remembered(&tried, "vah264enc", make(true)));
        assert!(remembered(&tried, "vah264enc", make(false)));
        assert_eq!(calls.get(), 2);
        // An element made whose pipeline could not be built: not tried again.
        forget_as_made(&tried, "vah264enc");
        assert!(!remembered(&tried, "vah264enc", make(true)));
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn an_element_the_registry_does_not_list_is_neither_usable_nor_broken() {
        gst::init().unwrap();
        assert!(!usable("vitralnosuchenc"));
        assert!(!broken("vitralnosuchenc"));
        // One that every GStreamer has is made.
        assert!(usable("videoconvert"));
        assert!(!broken("videoconvert"));
    }
}
