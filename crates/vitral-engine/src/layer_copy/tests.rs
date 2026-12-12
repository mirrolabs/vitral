// SPDX-License-Identifier: AGPL-3.0-only
//! Moved content is copied by the receiver, after a check.

use vitral_proto::{caps, Message, Rect};

use crate::{Engine, ScrollCopy};

const SIZE: u32 = 64;

/// A layer of SIZE x SIZE pixels, all sent, with a patterned 20x20 window
/// at `at` on a flat background.
fn screen(at: (u32, u32)) -> Vec<u32> {
    let mut pixels = vec![0x0020_4060; (SIZE * SIZE) as usize];
    for y in 0..20 {
        for x in 0..20 {
            pixels[((at.1 + y) * SIZE + at.0 + x) as usize] = 0x0100_0000 * (x + 1) + y * 977;
        }
    }
    pixels
}

fn engine(receiver_caps: u32) -> Engine {
    let mut e = crate::testing::engine(receiver_caps, SIZE, SIZE);
    e.update_layer(1, Rect::new(0, 0, SIZE, SIZE), &screen((5, 5)))
        .unwrap();
    e.commit(0, 0).unwrap();
    e
}

/// The pixels of `area` in a full picture.
fn cut(picture: &[u32], area: Rect) -> Vec<u32> {
    (area.y..area.y + area.h)
        .flat_map(|y| {
            let start = (y * SIZE + area.x) as usize;
            picture[start..start + area.w as usize].to_vec()
        })
        .collect()
}

/// The pixels sent as updates in `msgs`.
fn updated(msgs: &[Message]) -> u64 {
    msgs.iter()
        .map(|m| match m {
            Message::LayerUpdate { rect, .. } => rect.area(),
            _ => 0,
        })
        .sum()
}

#[test]
fn a_moved_window_is_copied_and_only_the_uncovered_part_sent() {
    let mut e = engine(caps::ALL);
    let after = screen((30, 25));
    let src = Rect::new(5, 5, 20, 20);
    let new = cut(&after, Rect::new(30, 25, 20, 20));
    assert!(e.copy_if_moved(1, src, 30, 25, &new).unwrap());
    e.update_layer(1, Rect::new(0, 0, SIZE, SIZE), &after)
        .unwrap();
    let msgs = e.commit(0, 0).unwrap();
    assert!(msgs.iter().any(|m| matches!(m, Message::LayerCopy { .. })));
    // The window's 400 pixels were not sent again: only the uncovered
    // background, which the bands round up to whole rows of the change.
    let mut without = engine(caps::ALL);
    without
        .update_layer(1, Rect::new(0, 0, SIZE, SIZE), &after)
        .unwrap();
    let all = updated(&without.commit(0, 0).unwrap());
    assert!(
        updated(&msgs) < all,
        "{} sent, {all} without the copy",
        updated(&msgs)
    );
}

#[test]
fn content_that_did_not_move_there_is_not_copied() {
    let mut e = engine(caps::ALL);
    let other = vec![0x00ff_ffff; 400];
    assert!(!e
        .copy_if_moved(1, Rect::new(5, 5, 20, 20), 30, 25, &other)
        .unwrap());
    assert!(!e
        .commit(0, 0)
        .unwrap()
        .iter()
        .any(|m| matches!(m, Message::LayerCopy { .. })));
}

#[test]
fn a_receiver_that_cannot_copy_gets_no_copy() {
    let mut e = engine(caps::ALL & !caps::LAYER_COPY);
    let new = cut(&screen((30, 25)), Rect::new(30, 25, 20, 20));
    assert!(!e
        .copy_if_moved(1, Rect::new(5, 5, 20, 20), 30, 25, &new)
        .unwrap());
}

#[test]
fn a_move_out_of_the_layer_is_refused() {
    let mut e = engine(caps::ALL);
    let new = vec![0; 400];
    assert!(!e
        .copy_if_moved(1, Rect::new(5, 5, 20, 20), 50, 50, &new)
        .unwrap());
}

/// A tall patterned page (`w` by `h`) shifted vertically by `scroll` rows,
/// with a moving 4px right-edge scrollbar thumb so `remaining` has both the
/// uncovered strip and a thin edge band.
fn scrolled_page(w: u32, h: u32, scroll: u32, thumb_y: u32) -> Vec<u32> {
    (0..h)
        .flat_map(|y| {
            (0..w).map(move |x| {
                if x >= w - 4 && y >= thumb_y && y < thumb_y + 24 {
                    return 0x00aa_bbcc;
                }
                let src_y = y + scroll;
                let base = 0x0010_2030u32.wrapping_add(src_y.wrapping_mul(0x0001_0307));
                base ^ (x.wrapping_mul(0x0003_0509))
            })
        })
        .collect()
}

fn tall_engine(receiver_caps: u32, w: u32, h: u32, initial: &[u32]) -> Engine {
    let mut e = crate::testing::engine(receiver_caps, w, h);
    e.update_layer(1, Rect::new(0, 0, w, h), initial).unwrap();
    e.commit(0, 0).unwrap();
    e
}

#[test]
fn copy_scrolled_sends_large_scroll_atomically_in_one_frame() {
    let (w, h) = (64, 200);
    let whole = Rect::new(0, 0, w, h);
    let before = scrolled_page(w, h, 0, 10);
    let after = scrolled_page(w, h, 60, 70);
    let mut e = tall_engine(caps::ALL, w, h, &before);
    assert!(e.takes_layer_copy());

    // Budget smaller than full layer (64*200 = 12800) so pacing would slice it,
    // but large enough for the 60 uncovered rows + thin scrollbar edge.
    let budget = u64::from(w * 80);
    let outcome = e.copy_scrolled(1, whole, &after, budget).unwrap();
    let ScrollCopy::Sent { pixels } = outcome else {
        panic!("expected atomic scroll send, got {outcome:?}");
    };
    assert!(pixels <= budget, "{pixels} > {budget}");
    assert!(e.take_scrolled());

    let msgs = e.commit(0, 0).unwrap();
    assert!(msgs.iter().any(|m| matches!(m, Message::LayerCopy { .. })));
    assert!(updated(&msgs) <= budget);

    let mut mirrored = Vec::new();
    assert!(e.mirrored(1, whole, &mut mirrored));
    assert_eq!(mirrored, after);
}

#[test]
fn copy_scrolled_returns_partial_when_uncovered_exceeds_budget() {
    let (w, h) = (64, 200);
    let whole = Rect::new(0, 0, w, h);
    let before = scrolled_page(w, h, 0, h);
    let after = scrolled_page(w, h, 60, h);
    let mut e = tall_engine(caps::ALL, w, h, &before);

    // Budget smaller than the 60 uncovered rows: LayerCopy runs, remaining waits.
    let outcome = e
        .copy_scrolled(1, whole, &after, u64::from(w * 20))
        .unwrap();
    let ScrollCopy::Partial {
        remaining: Some(rem),
    } = outcome
    else {
        panic!("expected partial scroll copy, got {outcome:?}");
    };
    assert_eq!(rem, Rect::new(0, 140, w, 60));
    assert!(e.take_scrolled());

    let rem_pixels: Vec<u32> = (rem.y..rem.y + rem.h)
        .flat_map(|y| {
            let start = (y * w + rem.x) as usize;
            after[start..start + rem.w as usize].iter().copied()
        })
        .collect();
    e.update_layer(1, rem, &rem_pixels).unwrap();
    let msgs = e.commit(0, 0).unwrap();
    assert!(msgs.iter().any(|m| matches!(m, Message::LayerCopy { .. })));

    let mut mirrored = Vec::new();
    assert!(e.mirrored(1, whole, &mut mirrored));
    assert_eq!(mirrored, after);
}

#[test]
fn copy_scrolled_handles_non_scroll_unchanged_and_missing_cap() {
    let (w, h) = (64, 200);
    let whole = Rect::new(0, 0, w, h);
    let before = scrolled_page(w, h, 0, 10);
    let mut e = tall_engine(caps::ALL, w, h, &before);

    assert_eq!(
        e.copy_scrolled(1, whole, &before, u64::from(w * 80))
            .unwrap(),
        ScrollCopy::Unchanged
    );

    let unrelated: Vec<u32> = (0..w * h)
        .map(|i| 0x00ff_0000u32 ^ i.wrapping_mul(0x0002_1337))
        .collect();
    assert_eq!(
        e.copy_scrolled(1, whole, &unrelated, u64::from(w * 80))
            .unwrap(),
        ScrollCopy::NotScrolled
    );
    assert!(!e.take_scrolled());
    let msgs = e.commit(0, 0).unwrap();
    assert!(!msgs
        .iter()
        .any(|m| matches!(m, Message::LayerCopy { .. } | Message::LayerUpdate { .. })));

    let mut no_copy = tall_engine(caps::ALL & !caps::LAYER_COPY, w, h, &before);
    assert!(!no_copy.takes_layer_copy());
    let after = scrolled_page(w, h, 60, 70);
    assert_eq!(
        no_copy
            .copy_scrolled(1, whole, &after, u64::from(w * 80))
            .unwrap(),
        ScrollCopy::NotScrolled
    );
}
