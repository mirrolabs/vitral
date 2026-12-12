// SPDX-License-Identifier: AGPL-3.0-only
//! How long the page took to show the screen, step by step, for the
//! sender's log (`Report`, sent with the health notes): from the moment the
//! page started to the first picture, and from each link opened again to
//! its first picture. A phone whose first picture came late then says
//! where the time went: the page itself, the decoders it asked about, a
//! way to the computer that did not answer, the secure handshake, or the
//! sender before its first picture. Apart from the link, which runs only in
//! a browser, so that its tests run anywhere.

// Used by the link, which only a browser builds.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

/// The most steps kept until a picture: links that keep failing add one
/// each, which need not all be said.
const MOST_STEPS: usize = 24;

/// The steps since the page started, or since the current link opened.
#[derive(Debug, Default)]
pub(crate) struct Startup {
    /// When the wait began, in milliseconds of the clock the steps are
    /// given in: the page's start first, then a link opened again.
    began: f64,
    steps: Vec<(String, f64)>,
    /// Steps left out past [`MOST_STEPS`].
    left_out: usize,
    /// The current link shows its picture already.
    showing: bool,
    /// Links opened since the page started.
    pub(crate) links: u32,
    /// How long after the page started its first picture showed.
    pub(crate) first: Option<f64>,
}

impl Startup {
    /// The page started at `began`.
    pub(crate) fn new(began: f64) -> Self {
        Self {
            began,
            ..Self::default()
        }
    }

    /// The page reached step `what` at `now`; said with the next picture.
    pub(crate) fn step(&mut self, what: impl Into<String>, now: f64) {
        if self.showing {
            return;
        }
        if self.steps.len() == MOST_STEPS {
            self.left_out += 1;
            return;
        }
        self.steps.push((what.into(), now - self.began));
    }

    /// A link starts at `now`, to `to`: the wait for its picture begins
    /// there, unless the page still waits for its first.
    pub(crate) fn link(&mut self, to: &str, now: f64) {
        self.links += 1;
        if self.showing {
            self.showing = false;
            self.began = now;
            self.steps.clear();
            self.left_out = 0;
        }
        let n = self.links;
        self.step(format!("link {n} to {to}"), now);
    }

    /// The link's picture showed at `now`: the first time, the notes that
    /// say how long it took and where the time went, each short enough for
    /// a report.
    pub(crate) fn picture(&mut self, now: f64) -> Vec<String> {
        if self.showing {
            return Vec::new();
        }
        self.showing = true;
        let total = now - self.began;
        let head = if self.first.is_none() {
            self.first = Some(total);
            format!("vitral: first picture {total:.0} ms after the page started")
        } else {
            format!(
                "vitral: picture {total:.0} ms after link {} started",
                self.links
            )
        };
        let mut steps: Vec<String> = self
            .steps
            .drain(..)
            .map(|(what, at)| format!("{at:.0} {what}"))
            .collect();
        if self.left_out > 0 {
            steps.push(format!("{} more steps", self.left_out));
            self.left_out = 0;
        }
        let mut notes = vec![head];
        let mut line = String::from("vitral: steps (ms):");
        for step in steps {
            let step: String = step.chars().take(MOST_STEP_CHARS).collect();
            if line.len() + step.len() + 2 > vitral_proto::MAX_TEXT {
                notes.push(std::mem::replace(
                    &mut line,
                    String::from("vitral: steps (ms):"),
                ));
            }
            line.push(' ');
            line.push_str(&step);
            line.push(',');
        }
        line.pop();
        notes.push(line);
        notes
    }
}

/// Where a link goes, for the steps: the host and port of a WebTransport
/// address, else the computer's WebSocket.
pub(crate) fn place(url: &str) -> String {
    let host = url
        .strip_prefix("https://")
        .and_then(|rest| rest.split('/').next())
        .filter(|host| !host.is_empty());
    match host {
        Some(host) => host.chars().take(64).collect(),
        None => "the computer's WebSocket".into(),
    }
}

/// The words of a link's step that say why it closed: `why`, whether the
/// browser said it was online (`navigator.onLine`), and the browser's own
/// error, if it gave one, kept to one short line of plain characters: a
/// link that did not reach the computer can then be told from one the
/// device's own network did not let out.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn closed_because(why: &str, online: Option<bool>, error: Option<&str>) -> String {
    let mut said = why.to_owned();
    if let Some(online) = online {
        said.push_str(&format!("; online: {online}"));
    }
    if let Some(error) = error {
        let error: String = error
            .chars()
            .map(|c| match c {
                ' '..='~' => c,
                _ if c.is_whitespace() => ' ',
                _ => '?',
            })
            .take(MOST_ERROR_CHARS)
            .collect();
        said.push_str("; ");
        said.push_str(error.trim());
    }
    said
}

/// The most characters of a browser's error a step keeps.
const MOST_ERROR_CHARS: usize = 120;
/// The most characters of one step a report keeps: within a note
/// ([`vitral_proto::MAX_TEXT`]) with its time and the line's start.
const MOST_STEP_CHARS: usize = 200;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_picture_says_each_step_since_the_page_started() {
        let mut s = Startup::new(1_000.0);
        s.step("decoders known", 1_210.0);
        s.link("10.55.0.2:7421", 1_220.0);
        s.step("link 1 closed (unreached)", 2_720.0);
        s.link("192.168.1.5:7421", 3_020.0);
        s.step("secure", 3_100.0);
        s.picture(3_400.0);
        assert_eq!(s.first, Some(2_400.0));
        let mut s = Startup::new(1_000.0);
        s.step("decoders known", 1_210.0);
        s.link("192.168.1.5:7421", 1_220.0);
        let notes = s.picture(1_820.0);
        assert_eq!(
            notes,
            [
                "vitral: first picture 820 ms after the page started",
                "vitral: steps (ms): 210 decoders known, 220 link 1 to 192.168.1.5:7421",
            ]
        );
        assert_eq!(s.first, Some(820.0));
        // Shown: nothing more is said until a link starts again.
        s.step("greeted", 1_900.0);
        assert!(s.picture(2_000.0).is_empty());
        s.link("192.168.1.5:7421", 10_000.0);
        s.step("secure", 10_080.0);
        let notes = s.picture(10_300.0);
        assert_eq!(notes[0], "vitral: picture 300 ms after link 2 started");
        assert_eq!(
            notes[1],
            "vitral: steps (ms): 0 link 2 to 192.168.1.5:7421, 80 secure"
        );
        assert_eq!(s.first, Some(820.0), "the first stays");
        assert_eq!(s.links, 2);
    }

    #[test]
    fn many_steps_fit_in_reports() {
        let mut s = Startup::new(0.0);
        for i in 0..40 {
            s.link("192.168.100.200:7421", f64::from(i) * 2_300.0);
        }
        let notes = s.picture(100_000.0);
        assert!(notes.len() > 2, "{notes:?}");
        assert!(notes.iter().all(|n| n.len() <= vitral_proto::MAX_TEXT));
        assert!(notes.last().unwrap().ends_with("16 more steps"));
    }

    #[test]
    fn a_link_is_named_by_its_host() {
        assert_eq!(place("https://192.168.1.5:7421/link"), "192.168.1.5:7421");
        assert_eq!(
            place("ws://127.0.0.1:7421/link"),
            "the computer's WebSocket"
        );
    }

    #[test]
    fn a_closed_link_says_whether_the_browser_was_online_and_its_error() {
        assert_eq!(
            closed_because(
                "the computer is unreachable",
                Some(false),
                Some("WebTransportError (session): Opening handshake failed.")
            ),
            "the computer is unreachable; online: false; \
             WebTransportError (session): Opening handshake failed."
        );
        assert_eq!(
            closed_because("unreached", Some(true), None),
            "unreached; online: true"
        );
        assert_eq!(closed_because("unreached", None, None), "unreached");
        // An error stays on one short line.
        let long = format!("Error: a\nb{}", "x".repeat(500));
        let said = closed_because("unreached", None, Some(&long));
        assert!(!said.contains('\n'));
        assert_eq!(said.chars().count(), "unreached; ".len() + MOST_ERROR_CHARS);
    }
}
