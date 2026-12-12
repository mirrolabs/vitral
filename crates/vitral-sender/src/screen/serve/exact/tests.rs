// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use std::collections::VecDeque;

use super::*;
use crate::inflight::{most_bytes, InFlight};

/// A 2304 by 1080 screen, as a phone's laptop records it.
const SCREEN: Rect = Rect {
    x: 0,
    y: 0,
    w: 2304,
    h: 1080,
};
/// What a pixel of a photograph costs once coded, in bytes.
const COST: u64 = 3;

#[test]
fn slices_cover_an_area_from_the_top() {
    let s = slices(Rect::new(8, 10, 100, 40));
    assert_eq!(
        s,
        [
            Rect::new(8, 10, 100, 16),
            Rect::new(8, 26, 100, 16),
            Rect::new(8, 42, 100, 8),
        ]
    );
    // Across a multiple of 512 columns: cut there.
    let s = slices(Rect::new(500, 0, 600, 16));
    assert_eq!(
        s,
        [
            Rect::new(500, 0, 12, 16),
            Rect::new(512, 0, 512, 16),
            Rect::new(1024, 0, 76, 16),
        ]
    );
    // Row slices keep the full width intact without mid-row 512 px notches.
    assert_eq!(
        row_slices(Rect::new(379, 258, 1773, 40)),
        [
            Rect::new(379, 258, 1773, 16),
            Rect::new(379, 274, 1773, 16),
            Rect::new(379, 290, 1773, 8),
        ]
    );
}

#[test]
fn what_does_not_fit_waits_and_a_missing_picture_stops() {
    let parts = [
        Some(Rect::new(0, 0, 10, 10)),
        Some(Rect::new(0, 10, 10, 10)),
    ];
    let mut queued = 0;
    let left = within(parts, Some(50), |a| {
        queued += a.map_or(0, |a| a.area() as usize);
        Ok(Some(queued))
    })
    .unwrap();
    assert_eq!(left, [Rect::new(0, 10, 10, 10)]);
    // With no room, everything goes; the whole screen too.
    let left = within([None, Some(SCREEN)], None, |_| Ok(Some(usize::MAX))).unwrap();
    assert!(left.is_empty());
    let left = within(parts, Some(50), |_| Ok(None)).unwrap();
    assert!(left.is_empty());
}

/// A whole screen of a photograph changed on a phone's 20 Mbit/s link with a
/// 4 ms round trip, the pace planning all of it at once, as it does when a
/// pixel cost little of late: what is in flight at each frame, the most,
/// and the frames it takes to go.
fn whole_screen(room: bool) -> (usize, u32) {
    let per_second: f64 = 20e6 / 8.0;
    let tick = 1.0 / 60.0;
    let shortest = Some(4_000);
    let budget = (per_second / 60.0) as usize;
    let mut in_flight = InFlight::default();
    // The frames on the link, oldest first: number and bytes still to go.
    let mut link: VecDeque<(u64, f64)> = VecDeque::new();
    let mut waiting = vec![SCREEN];
    let (mut most, mut seq) = (0, 0);
    for frame in 1..=600 {
        // The link carries a tick's bytes; a frame that arrived is
        // acknowledged.
        let mut carried = per_second * tick;
        while let Some((n, left)) = link.front_mut() {
            let now = carried.min(*left);
            (*left, carried) = (*left - now, carried - now);
            if *left > 0.0 {
                break;
            }
            in_flight.acked(0, *n);
            link.pop_front();
        }
        if waiting.is_empty() && link.is_empty() {
            return (most, frame);
        }
        if waiting.is_empty() || !in_flight.room(shortest) {
            continue;
        }
        let parts: Vec<Option<Rect>> = waiting.drain(..).flat_map(slices).map(Some).collect();
        // A slow link crowds: its round trips grow.
        let allowed = room
            .then(|| crate::held::exact_room(budget, in_flight.bytes(), shortest, true, false))
            .flatten();
        let mut queued = 0;
        waiting = within(parts, allowed, |a| {
            queued += a.map_or(0, |a| (a.area() * COST) as usize);
            Ok(Some(queued))
        })
        .unwrap();
        seq += 1;
        in_flight.sent(0, seq, queued, false);
        link.push_back((seq, queued as f64));
        most = most.max(in_flight.bytes());
    }
    (most, u32::MAX)
}

#[test]
fn a_whole_screen_change_never_puts_more_than_the_budget_in_flight() {
    let allowed = most_bytes(Some(4_000));
    let slice = (u64::from(SLICE_COLUMNS * SLICE_ROWS) * COST) as usize;
    let (most, frames) = whole_screen(true);
    eprintln!(
        "within the room: at most {} KB in flight, {frames} frames",
        most / 1024
    );
    assert!(most <= allowed + slice, "{} KB in flight", most / 1024);
    // The screen still goes, at the link's rate: 7.5 MB at 2.5 MB/s.
    assert!(frames < 4 * 60, "{frames} frames");
    // Planned whole, it was all in flight at once.
    let (most, _) = whole_screen(false);
    assert!(most > 7 << 20, "{} KB in flight", most / 1024);
}

#[test]
fn a_calm_link_takes_a_menu_whole() {
    use crate::held::exact_room;
    // A menu of a few hundred kilobytes on a calm link: no limit, one frame.
    assert_eq!(exact_room(40 * 1024, 0, Some(5_000), false, false), None);
    assert_eq!(
        exact_room(40 * 1024, 900 * 1024, Some(5_000), false, false),
        None
    );
    // Crowded, or a megabyte already on its way: held within the room.
    assert!(exact_room(40 * 1024, 0, Some(5_000), true, false).is_some());
    assert!(exact_room(40 * 1024, 2 * 1024 * 1024, Some(5_000), false, false).is_some());
}

#[test]
fn exact_updates_leave_the_link_to_a_video_that_shows() {
    use crate::held::exact_room;
    // A calm link with nothing in flight, a video showing: a frame's exact
    // updates stay within its share of the rate, and the video's frames
    // never wait behind megabytes.
    assert_eq!(
        exact_room(40 * 1024, 0, Some(5_000), false, true),
        Some(40 * 1024)
    );
    // With the room the bytes in flight leave of 96 KB, 32 KB at least.
    assert_eq!(
        exact_room(40 * 1024, 80 * 1024, Some(5_000), false, true),
        Some(32 * 1024)
    );
    assert_eq!(
        exact_room(400 * 1024, 30 * 1024, Some(5_000), false, true),
        Some(66 * 1024)
    );
}
