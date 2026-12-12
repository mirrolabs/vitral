// SPDX-License-Identifier: AGPL-3.0-only
//! The desktop's windows, told to the receivers of a screen that serves
//! them, and their requests answered ([`crate::bring`]). Only the main part
//! of a link split in screens is told and asked: the list goes once a link.

use std::sync::Arc;

use vitral_proto::Message;
use vitral_transport::log_lines;

use super::{Connected, Latest};
use crate::bring::{Here, Viewer};
use crate::Result;

/// Wakes the screen when the list changes, while what this returns is
/// kept.
pub(super) fn watch(
    here: Option<&Here>,
    latest: &Arc<Latest>,
) -> Option<Arc<dyn Fn() + Send + Sync>> {
    let here = here?;
    let woken = Arc::downgrade(latest);
    let watcher: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        if let Some(latest) = woken.upgrade() {
            latest.wake();
        }
    });
    here.desk.watch(&watcher);
    Some(watcher)
}

/// Tells the receiver what changed of the list and of the text focus on
/// this screen, once its requests are answered.
pub(super) fn tell(
    c: &mut Connected,
    here: Option<&Here>,
    latest: &Latest,
    program: &str,
) -> Result<()> {
    let Some(here) = here else {
        drop_asked(
            c,
            program,
            "this screen does not list the desktop's windows",
        );
        return Ok(());
    };
    if !c.receiver.takes_windows() || !c.receiver.is_main() {
        // The device's user asked for the list, which comes once the user
        // here logs in again: said, for the application to tell them.
        if c.receiver.awaits_windows() && c.receiver.is_main() && !c.listed.asked.is_empty() {
            say!(program, "{}", log_lines::WINDOWS_AFTER_LOGIN);
        }
        let why = match c.receiver.is_main() {
            true => "the window list was not offered to it",
            false => "it came through another of its screens",
        };
        drop_asked(c, program, why);
        return Ok(());
    }
    let viewer = Viewer {
        device: &c.receiver.device,
        name: &c.receiver.name,
        extends: c.receiver.extends,
        size: latest.size(),
        integer_scale: c.receiver.takes_integer_scale(),
    };
    let news = here.news(&mut c.listed, viewer);
    c.receiver.tell_windows(&news)
}

/// Drops the receiver's requests, saying in the log why each `ScreenRequest`
/// among them is not done.
fn drop_asked(c: &mut Connected, program: &str, why: &str) {
    for request in c.listed.asked.drain(..) {
        if let Some(line) = dropped(&c.receiver.device, &request, why) {
            say!(program, "{line}");
        }
    }
}

/// The line that says `device`'s `request` is ignored, and `why`, where it
/// is a `ScreenRequest`.
fn dropped(device: &str, request: &Message, why: &str) -> Option<String> {
    let Message::ScreenRequest { action, value } = *request else {
        return None;
    };
    Some(format!(
        "device {device} asked for its screen (action {action}, value {value}): \
         ignored, {why}"
    ))
}

#[cfg(test)]
mod tests {
    use vitral_proto::{screen_request, Message};

    use super::dropped;

    #[test]
    fn a_screen_request_dropped_is_said_with_why() {
        let request = Message::ScreenRequest {
            action: screen_request::MIRROR,
            value: 1,
        };
        assert_eq!(
            dropped("03d8", &request, "the window list was not offered to it").as_deref(),
            Some(
                "device 03d8 asked for its screen (action 1, value 1): ignored, \
                 the window list was not offered to it"
            )
        );
        let list = Message::WindowRequest {
            action: 0,
            id: 0,
            screen: 0,
        };
        assert_eq!(dropped("03d8", &list, "why"), None);
    }
}
