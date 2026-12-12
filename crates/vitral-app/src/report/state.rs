// SPDX-License-Identifier: AGPL-3.0-only
//! What the application does, as a problem report says it: the screen
//! shown, the settings of sharing, and what sharing and receiving do. Only
//! counts and kinds: no device's name.

use crate::receive::{Receive, Receiving};
use crate::share::{Share, Sharing};

/// The application's state, one `name: value` a line, on `screen`.
pub fn state(screen: &str, share: &Share, receive: &Receive) -> Vec<(&'static str, String)> {
    let mut lines = vec![
        ("screen", screen.to_owned()),
        ("settings", format!("{:?}", share.settings)),
        ("sharing", sharing(share.sharing.as_ref())),
    ];
    lines.extend(share.error.clone().map(|e| ("sharing could not start", e)));
    lines.push(("receiving", receiving(receive.receiving.as_ref())));
    lines.extend(
        receive
            .error
            .clone()
            .map(|e| ("receiving could not start", e)),
    );
    lines
}

/// What sharing does: how far it went, its devices, how they show the
/// screen, its video, its figures and its last problem.
fn sharing(sharing: Option<&Sharing>) -> String {
    let Some(s) = sharing else {
        return "no".to_owned();
    };
    let how_far = match (s.ended, &s.address) {
        (Some(_), _) => "ended",
        (None, Some(_)) => "running",
        (None, None) => "starting",
    };
    let connected = s.devices.iter().filter(|d| d.connected).count();
    let usb = s.devices.iter().filter(|d| d.connected && d.usb).count();
    let mirrored = s.devices.iter().filter(|d| d.mirror).count();
    let codecs = match &s.codecs {
        Some(Some(codecs)) => codecs.clone(),
        Some(None) => "no encoder".to_owned(),
        None => "not said".to_owned(),
    };
    let problem = s
        .problem
        .as_ref()
        .map_or_else(|| "none".to_owned(), |(kind, _)| format!("{kind:?}"));
    format!(
        "{how_far} for {} s, to {:?}; {} devices, {connected} connected ({usb} by USB), \
         {mirrored} mirroring; {}; video: {codecs}{}; {:?}; last problem: {problem}",
        s.started.elapsed().as_secs(),
        s.target,
        s.devices.len(),
        if s.extends { "extends" } else { "mirrors" },
        if s.video_uncoded { ", uncoded" } else { "" },
        s.stats,
    )
}

/// What receiving does.
fn receiving(receiving: Option<&Receiving>) -> String {
    let Some(r) = receiving else {
        return "no".to_owned();
    };
    let problem = r
        .problem
        .as_ref()
        .map_or_else(|| "none".to_owned(), |(kind, _)| format!("{kind:?}"));
    format!(
        "{}; {}; last problem: {problem}",
        if r.ended {
            "ended"
        } else if r.listening {
            "listening"
        } else {
            "starting"
        },
        if r.showing.is_some() {
            "showing a computer's screen"
        } else {
            "showing nothing"
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_state_says_what_runs_and_why_not() {
        let mut share = Share::default();
        share.error = Some("vitral-display".into());
        let lines = state("home", &share, &Receive::default());
        let value = |name| lines.iter().find(|(n, _)| *n == name).map(|(_, v)| v);
        assert_eq!(value("screen").unwrap(), "home");
        assert_eq!(value("sharing").unwrap(), "no");
        assert_eq!(value("sharing could not start").unwrap(), "vitral-display");
        assert_eq!(value("receiving").unwrap(), "no");
        assert!(value("settings").unwrap().contains("target: Browsers"));
        assert!(value("receiving could not start").is_none());
    }
}
