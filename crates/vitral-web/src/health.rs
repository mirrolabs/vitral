// SPDX-License-Identifier: AGPL-3.0-only
//! How the link fares on this side, said to the sender for its log
//! (`Report`, sent by the link): a pause in what arrives (the network) is
//! told apart from a pause in applying what arrived (this page), so that a
//! link let go for silence can be traced to its cause. Apart from the link,
//! which runs only in a browser, so that its tests run anywhere.

// Used by the link, which only a browser builds.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

/// A pause longer than this, in milliseconds, is reported.
const PAUSE_MS: f64 = 1500.0;
/// The most notes kept for the sender, the oldest dropped.
const MOST_NOTES: usize = 8;

/// What arrived and what was applied, and when.
#[derive(Default)]
pub(crate) struct Health {
    /// When data last arrived, and when a frame was last applied, by the
    /// browser's clock; 0 before the first.
    arrived: f64,
    applied: f64,
    /// When the link's first frame was applied; 0 before it.
    first_applied: f64,
    /// Notes not yet sent: kept across links, so that what came before a
    /// link was let go is said on the next.
    pub(crate) notes: Vec<String>,
    /// The sender takes reports on this link.
    pub(crate) taken: bool,
    /// When the page's own timer last ran ([`TICK_MS`]), the longest it went
    /// without running since data last arrived, and since when it has run
    /// continuously without a pause longer than [`STOPPED_MS`]: a page the
    /// browser stopped is told apart from a network that carried nothing, yet
    /// a link that stays dead after the page wakes is still reopened.
    ticked: f64,
    stopped: f64,
    running_since: f64,
    /// When the page says what it shows ([`crate::check`]).
    pub(crate) checks: crate::check::Checks,
    /// Last frame sequence acknowledged on the current link.
    pub(crate) last_ack: Option<u64>,
    /// The latest acknowledgement, sent again while nothing arrives
    /// ([`crate::ack_again`]).
    pub(crate) again: crate::ack_again::AckAgain,
    /// The link stopped in the middle of a message ([`Health::mid_message`]).
    mid: bool,
}

/// How long a link may bring nothing, in milliseconds, before the page
/// opens a new one beside it ([`crate::standby`]).
///
/// The sender sends something every 50 ms on a still screen, and holds its
/// frames only for a round trip while it waits for acknowledgements, so a
/// link silent this long while the page ran is stalled. 1 s is above the
/// usual Wi-Fi pauses of about 0.6 s. A phone's browser stopped carrying a
/// link both ways as a finger pressed a window's maximize button, and the
/// screen stood still until the new link took over: 1.5 s of silence, then
/// 1.1 s to open it.
pub(crate) const STALLED_MS: f64 = 1000.0;
/// The same before the link's first frame: between its greeting and its
/// first picture a sender may be silent for seconds while it prepares the
/// screen, as Windows does when it adds a display or gives one the device's
/// size. A link opened again then started all that again, and the first
/// picture of a phone came after 9 s instead of 3.
const STALLED_AT_FIRST_MS: f64 = 10_000.0;
/// The same for a link that stopped in the middle of a message: the rest of
/// it is on its way, held by the Wi-Fi, which on a phone and a laptop that
/// shared it held a 600 KB burst of video for 1.1 s. A new link then sent
/// the whole screen again, 2.5 MB over the same crowded air, and the screen
/// stood still for seconds where it would have gone on.
const STALLED_MID_MS: f64 = 3000.0;
/// How long after its first frame a link is not taken for stalled, in
/// milliseconds.
///
/// Right after the first picture a sender starts what the device asked for,
/// a video layer and its encoder among them, and a page draws and decodes
/// for the first time: a phone's sender sent nothing for 0.4 s then, on a
/// link whose session had taken 3.4 s to open. A new link opened then shows
/// "reconnecting" over a screen that just appeared. A link silent since its
/// first picture is still found, [`FRESH_MS`] after it.
const FRESH_MS: f64 = 3000.0;

/// How often the page's own timer runs, in milliseconds.
pub(crate) const TICK_MS: i32 = 150;
/// A timer later than this, in milliseconds, means the page was stopped.
const STOPPED_MS: f64 = 1000.0;

impl Health {
    fn note(&mut self, text: String) {
        if self.notes.len() == MOST_NOTES {
            self.notes.remove(0);
        }
        self.notes.push(text);
    }

    /// Data arrived at `now`.
    pub(crate) fn arrived(&mut self, now: f64) {
        if self.arrived > 0.0 && now - self.arrived > PAUSE_MS {
            let gap = (now - self.arrived) / 1000.0;
            let page = self.page_meanwhile(now);
            self.note(format!("nothing arrived for {gap:.1} s ({page})"));
        }
        if let Some((times, seq)) = self.again.arrived() {
            self.note(format!(
                "frame {seq} acknowledged again {times} times while nothing arrived"
            ));
        }
        self.arrived = now;
        self.stopped = 0.0;
    }

    /// When data last arrived on this link, by the browser's clock; 0
    /// before the first.
    pub(crate) fn last_arrived(&self) -> f64 {
        self.arrived
    }

    /// The link was last read at `at`: data arrived then, though no record
    /// may be whole yet.
    pub(crate) fn read(&mut self, at: f64) {
        if self.arrived > 0.0 && at > self.arrived {
            self.arrived = at;
        }
    }

    /// The page's own timer ran at `now`.
    pub(crate) fn tick(&mut self, now: f64) {
        if self.ticked > 0.0 {
            let gap = now - self.ticked;
            self.stopped = self.stopped.max(gap);
            if gap > STOPPED_MS {
                self.running_since = now;
            } else if self.running_since == 0.0 {
                self.running_since = self.ticked;
            }
        } else {
            self.running_since = now;
        }
        self.ticked = now;
    }

    /// Whether the page itself was stopped during a pause ending at `now`.
    fn page_meanwhile(&self, now: f64) -> String {
        let stopped = self.stopped.max(if self.ticked > 0.0 {
            now - self.ticked
        } else {
            0.0
        });
        if stopped > STOPPED_MS {
            format!("this page was itself stopped for {:.1} s", stopped / 1000.0)
        } else {
            "this page ran meanwhile".to_owned()
        }
    }

    /// A frame was applied at `now`, with `backlog` messages still to apply
    /// and a video picture `waiting` or not.
    pub(crate) fn applied(&mut self, now: f64, backlog: usize, waiting: bool) {
        // A pause in applying while data went on arriving: this side.
        if self.applied > 0.0 && now - self.applied > PAUSE_MS && self.arrived > self.applied {
            let gap = (now - self.applied) / 1000.0;
            self.note(format!(
                "no frame applied for {gap:.1} s while data arrived ({backlog} messages waiting{}; {})",
                if waiting {
                    ", a video picture awaited"
                } else {
                    ""
                },
                self.page_meanwhile(now)
            ));
        }
        if self.applied == 0.0 {
            self.first_applied = now;
        }
        self.applied = now;
    }

    /// A new link: the clocks start again, the notes stay.
    pub(crate) fn restart(&mut self) {
        self.arrived = 0.0;
        self.applied = 0.0;
        self.first_applied = 0.0;
        self.stopped = 0.0;
        self.running_since = 0.0;
        self.taken = false;
        self.last_ack = None;
        self.again = Default::default();
    }

    /// Says whether the link stopped in the middle of a message, read part
    /// of the way: then it is stalled after [`STALLED_MID_MS`].
    pub(crate) fn mid_message(&mut self, mid: bool) {
        self.mid = mid;
    }

    /// True if nothing arrived for [`STALLED_MS`] by `now` though data had
    /// arrived and the page itself ran meanwhile (either continuously since
    /// the last data, or for more than [`STALLED_MS`] after waking from a
    /// browser pause): the link is stuck. A new link is then opened `beside`
    /// it ([`crate::standby`]), or in its place; which is said in the notes
    /// for the sender. Before the link's first frame, [`STALLED_AT_FIRST_MS`];
    /// and never within [`FRESH_MS`] of that frame.
    pub(crate) fn stalled(&mut self, now: f64, beside: bool) -> bool {
        let silent = now - self.arrived;
        let (most, when) = if self.applied > 0.0 && self.mid {
            (STALLED_MID_MS, " in the middle of a message")
        } else if self.applied > 0.0 {
            (STALLED_MS, "")
        } else {
            (STALLED_AT_FIRST_MS, " before the first picture")
        };
        let current_gap = if self.ticked > 0.0 {
            now - self.ticked
        } else {
            0.0
        };
        let ran_long_enough = self.stopped <= STOPPED_MS
            || (self.running_since > 0.0 && now - self.running_since > most);
        let fresh = self.applied > 0.0 && now - self.first_applied < FRESH_MS;
        let stuck = self.arrived > 0.0
            && silent > most
            && !fresh
            && current_gap <= STOPPED_MS
            && ran_long_enough;
        if stuck {
            let then = if beside {
                "a new link is opened beside it"
            } else {
                "the link is opened again"
            };
            self.note(format!(
                "nothing arrived for {:.1} s{when}: {then}",
                silent / 1000.0
            ));
        }
        stuck
    }

    /// True if the link brought data within [`STALLED_MS`] of `now`: it
    /// is alive, as the sender sends something every 50 ms on a still
    /// screen. A page seen again keeps such a link ([`crate::link::resume`]).
    pub(crate) fn alive(&self, now: f64) -> bool {
        self.arrived > 0.0 && now - self.arrived < STALLED_MS
    }

    /// The link closed, for `why`: the time until the next link is no
    /// pause of it.
    pub(crate) fn closed(&mut self, why: &str) {
        let why: String = why.chars().filter(|c| !c.is_control()).take(120).collect();
        self.note(format!("the link closed: {why}"));
        self.restart();
    }
}

/// Compact link-layer stall details kept well within [`vitral_proto::MAX_TEXT`]
/// so stall reports distinguish unframed bytes, partial messages, and in-flight
/// writes from dropped acknowledgements.
pub(crate) fn transport_detail(
    last_ack: Option<u64>,
    mid_message: bool,
    pending_bytes: Option<f64>,
    writes_pending: Option<f64>,
    write_totals: Option<(f64, f64)>,
) -> String {
    let ack = last_ack.map_or_else(|| "none".to_owned(), |seq| seq.to_string());
    let transport = match (pending_bytes, writes_pending, write_totals) {
        (Some(pending), Some(writes), Some((queued, batches))) if queued > 0.0 => format!(
            "pending {pending:.0} B, {writes:.0} writes pending ({queued:.0} sent in {batches:.0} batches)"
        ),
        (Some(pending), Some(writes), _) => {
            format!("pending {pending:.0} B, {writes:.0} writes pending")
        }
        _ => "transport counters unavailable".to_owned(),
    };
    format!("vitral: link detail: last ack {ack}, mid-message {mid_message}, {transport}")
}

#[cfg(test)]
mod tests;
