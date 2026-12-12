// SPDX-License-Identifier: AGPL-3.0-only
//! A receiver that arrives at a screen served.

use super::{Connected, Input};
use crate::ConnectedReceiver;

/// Adds a receiver; one of a device already shown takes its place. Its
/// input goes to the desktop as it comes off the link where the desktop
/// takes it from any thread ([`Input::feed`]).
pub(super) fn welcome(
    connected: &mut Vec<Connected>,
    mut arrived: ConnectedReceiver,
    input: &impl Input,
    program: &'static str,
) {
    if let Some(index) = connected
        .iter()
        .position(|c| c.receiver.device == arrived.device)
    {
        let old = connected.remove(index);
        say!(
            program,
            "{} takes its screen back from another tab or window",
            arrived.name
        );
        old.receiver.replaced(&mut |release| {
            let _ = input.deliver(release);
        });
    }
    if let Some(feed) = input.feed() {
        // A thread that cannot start leaves its input to this one.
        if let Err(e) = arrived.play_at_once(feed, program) {
            say!(
                program,
                "{}: input waits for the pictures: {e}",
                arrived.name
            );
        }
    }
    connected.push(Connected::new(arrived, program));
}
