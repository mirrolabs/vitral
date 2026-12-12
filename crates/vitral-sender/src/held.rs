// SPDX-License-Identifier: AGPL-3.0-only
//! What holds a receiver's next frame at the sender: the frames in flight,
//! their bytes, or what the link has not taken yet ([`ConnectedReceiver::held`]).

use std::fmt;

use crate::{inflight, ConnectedReceiver};

/// Why flow control holds the next frame of a receiver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// As many frames wait for their acknowledgement as the window allows:
    /// `window`, of `full` over the link's shortest round trip, cut while
    /// the recent round trips (their median, `median_us`) are long.
    Frames {
        waiting: u64,
        window: u64,
        full: u64,
        median_us: Option<u64>,
        shortest_us: Option<u64>,
    },
    /// The frames in flight carry `bytes`, at least the most allowed.
    Bytes { bytes: usize, most: usize },
    /// The link has not taken `queued` bytes yet.
    Writer { queued: usize },
}

impl fmt::Display for Held {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ms =
            |us: Option<u64>| us.map_or("?".to_owned(), |us| format!("{:.0}", us as f64 / 1e3));
        match *self {
            Held::Frames {
                waiting,
                window,
                full,
                median_us,
                shortest_us,
            } => write!(
                f,
                "frames in flight {waiting} of {window} (of {full} for the round trip; \
                 recent median {} ms, shortest {} ms)",
                ms(median_us),
                ms(shortest_us)
            ),
            Held::Bytes { bytes, most } => {
                write!(f, "{} KB in flight of {} KB", bytes / 1024, most / 1024)
            }
            Held::Writer { queued } => write!(f, "the link writer holds {} KB", queued / 1024),
        }
    }
}

#[cfg(feature = "video")]
/// The fewest bytes of exact updates a frame of a steady screen may carry,
/// whatever is in flight: what waits keeps going, a slice or two a frame.
const LEAST_EXACT: usize = 32 * 1024;

#[cfg(feature = "video")]
/// The bytes on their way below which a calm link takes a steady screen's
/// exact updates whole: a menu or a page of a few hundred kilobytes goes in
/// one frame, as one picture, rather than in slices that build it up tile
/// by tile.
const CALM_MOST: usize = 1024 * 1024;

#[cfg(feature = "video")]
/// The most bytes of exact updates the next frame of a steady screen may
/// queue, if any limit: none while the link is calm (its round trips have
/// not grown, [`crate::flow::Window::crowding`]) and holds less than
/// [`CALM_MOST`] in flight; otherwise, with `in_flight` bytes on their way
/// over a link whose shortest round trip is `shortest_us` microseconds, if
/// known, within `budget`, the frame's share of the rate, and within the
/// room the bytes in flight leave of [`inflight::most_bytes`]; at least
/// [`LEAST_EXACT`].
///
/// While a video shows on the receiver (`film`), there is always a limit:
/// the video's frames share the link with the exact updates, and wait
/// behind the bytes in flight. A calm link took the
/// exact pixels below a film whole, 1764 KB in flight against 96 KB
/// allowed, and the film stood until they were acknowledged.
pub(crate) fn exact_room(
    budget: usize,
    in_flight: usize,
    shortest_us: Option<u64>,
    crowded: bool,
    film: bool,
) -> Option<usize> {
    if !film && !crowded && in_flight < CALM_MOST {
        return None;
    }
    let room = inflight::most_bytes(shortest_us).saturating_sub(in_flight);
    Some(budget.min(room).max(LEAST_EXACT))
}

impl ConnectedReceiver {
    #[cfg(feature = "video")]
    /// The most bytes of exact updates the next frame of a steady screen
    /// may queue, for a frame `budget`, while a video shows on the
    /// receiver or not (`film`), as [`exact_room`] counts them.
    pub(crate) fn exact_room(&self, budget: usize, film: bool) -> Option<usize> {
        exact_room(
            budget,
            self.pacing.in_flight.bytes(),
            self.pacing.flow.shortest(),
            self.pacing.flow.crowding() < 1.0,
            film,
        )
    }

    /// Says whether a video shows on the receiver, whose frames then go on
    /// through a late acknowledgement ([`crate::flow::Window::set_film`]).
    pub fn set_film_flow(&mut self, film: bool) {
        self.pacing.flow.set_film(film);
    }

    /// Lets at least 2 frames be in flight however crowded the link, for a
    /// screen that is `steady` ([`crate::flow::Window::set_least`]).
    pub fn set_steady_flow(&mut self, steady: bool) {
        self.pacing.flow.set_least(if steady { 2 } else { 1 });
    }

    /// Why flow control holds the next frame of `output`, for a screen that
    /// changes up to `fps` times a second with `max_in_flight` frames asked
    /// ([`Self::may_send`]); `None` if a frame may go now.
    pub fn held(&self, output: u16, max_in_flight: u64, fps: u32) -> Option<Held> {
        self.pacing.frame_rate.set(fps);
        let flow = &self.pacing.flow;
        let window = flow.allowed_frames(fps, max_in_flight);
        let waiting = self.engine.unacknowledged(output);
        if window != 0 && waiting >= window {
            return Some(Held::Frames {
                waiting,
                window,
                full: flow.frames(fps, max_in_flight),
                median_us: flow.recent_median(),
                shortest_us: flow.shortest(),
            });
        }
        let in_flight = &self.pacing.in_flight;
        if !in_flight.room(flow.shortest()) {
            let most = inflight::most_bytes(flow.shortest());
            return Some(Held::Bytes {
                bytes: in_flight.bytes(),
                most,
            });
        }
        let queued = self.writer.waiting();
        (!inflight::link_takes(queued)).then_some(Held::Writer { queued })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_holds_a_frame_is_said_with_its_figures() {
        let frames = Held::Frames {
            waiting: 1,
            window: 1,
            full: 4,
            median_us: Some(212_000),
            shortest_us: Some(14_000),
        };
        assert_eq!(
            frames.to_string(),
            "frames in flight 1 of 1 (of 4 for the round trip; recent median 212 ms, shortest 14 ms)"
        );
        let bytes = Held::Bytes {
            bytes: 200 * 1024,
            most: 96 * 1024,
        };
        assert_eq!(bytes.to_string(), "200 KB in flight of 96 KB");
        let writer = Held::Writer { queued: 300 * 1024 };
        assert_eq!(writer.to_string(), "the link writer holds 300 KB");
    }
}
