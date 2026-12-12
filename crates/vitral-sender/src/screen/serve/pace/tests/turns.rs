// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super::super`]: the turns of what waits above and below
//! while the whole screen keeps changing.

use super::*;

/// The frames in which each row of a phone's screen of `size` went, over
/// `frames` frames in which all of it changed, the finger at row `finger`,
/// each frame of `budget` bytes.
fn rows_sent(size: (u32, u32), finger: i32, budget: usize, frames: u32) -> Vec<Vec<u32>> {
    let mut pace = Pace::default();
    pace.input(&Message::Touch {
        output: 0,
        id: 1,
        phase: vitral_proto::touch::MOVE,
        x: 600,
        y: finger,
        size: 0,
    });
    let mut sent = vec![Vec::new(); size.1 as usize];
    let mut unsent = Changed::Nothing;
    for frame in 0..frames {
        // A page that scrolls: every row changes in every frame.
        unsent = unsent.and(Changed::Everything);
        let (now, later) = pace.bands(unsent, Some(size), budget);
        if let Changed::Area(r) = now {
            for y in r.y..r.y + r.h {
                sent[y as usize].push(frame);
            }
        }
        unsent = later;
    }
    sent
}

#[test]
fn every_row_gets_its_turn_while_the_whole_screen_keeps_changing() {
    // A phone's screen; bands of 54 rows, as at about 30 Mbit/s and 60
    // frames a second.
    let size = (2340, 1080);
    let sent = rows_sent(size, 900, 64_000, 600);
    // The longest any row waited between two of its turns, in frames.
    let longest = sent
        .iter()
        .enumerate()
        .map(|(y, frames)| {
            assert!(!frames.is_empty(), "row {y} never went");
            let gaps = frames.windows(2).map(|w| w[1] - w[0]);
            gaps.chain([frames[0]]).max().unwrap_or(0)
        })
        .max()
        .unwrap();
    // Every row above the finger, a band each turn: 16 bands every eighth
    // frame, about two seconds. From the top each turn, the rows in the
    // middle of the screen never went while the page scrolled.
    assert!(longest <= 8 * 1080 / 54 + 8, "{longest} frames");
}
