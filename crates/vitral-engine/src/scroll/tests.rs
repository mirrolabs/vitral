// SPDX-License-Identifier: AGPL-3.0-only
//! A page scrolled around an animation inside it is copied in runs.

use vitral_proto::{caps, Message, Rect};

use crate::Engine;

const W: u32 = 64;
const H: u32 = 120;

/// Rows `rows` of a page of distinct rows.
fn page(rows: std::ops::Range<u32>) -> Vec<u32> {
    rows.flat_map(|y| (0..W).map(move |x| (y * 7919 + x * 31) & 0x00ff_ffff))
        .collect()
}

fn engine() -> Engine {
    crate::testing::engine(caps::ALL, W, H)
}

/// The pixels a receiver ends with from `start` after `msgs`.
fn apply(start: &[u32], msgs: &[Message]) -> Vec<u32> {
    let mut image = start.to_vec();
    for msg in msgs {
        match msg {
            Message::LayerCopy {
                src, dst_x, dst_y, ..
            } => vitral_codec::copy_rect(&mut image, W, *src, *dst_x, *dst_y),
            Message::LayerUpdate {
                rect,
                encoding,
                data,
                ..
            } => {
                let pixels =
                    vitral_codec::decode(*encoding, data, rect.area() as usize, rect.w).unwrap();
                for row in 0..rect.h {
                    let at = ((rect.y + row) * W + rect.x) as usize;
                    let from = (row * rect.w) as usize;
                    image[at..at + rect.w as usize]
                        .copy_from_slice(&pixels[from..from + rect.w as usize]);
                }
            }
            _ => {}
        }
    }
    image
}

#[test]
fn a_page_scrolled_around_an_animation_is_copied_in_runs() {
    let mut e = engine();
    let before = page(0..H);
    e.update_layer(1, Rect::new(0, 0, W, H), &before).unwrap();
    e.commit(0, 0).unwrap();
    // Scrolled by 10 rows, and an animation at rows 50 to 70 of the screen
    // drew something new meanwhile.
    let mut after = page(10..H + 10);
    for y in 50..70 {
        for x in 0..W {
            after[(y * W + x) as usize] = 0x00ab_cdef ^ (x * 977 + y);
        }
    }
    e.update_layer(1, Rect::new(0, 0, W, H), &after).unwrap();
    assert!(e.take_scrolled());
    let msgs = e.commit(0, 0).unwrap();
    let copies = msgs
        .iter()
        .filter(|m| matches!(m, Message::LayerCopy { .. }))
        .count();
    assert_eq!(copies, 2, "the rows above and below the animation");
    // Only the animation and the rows the scroll uncovered went as pixels.
    let updated: u32 = msgs
        .iter()
        .filter_map(|m| match m {
            Message::LayerUpdate { rect, .. } => Some(rect.h),
            _ => None,
        })
        .sum();
    assert!(updated <= 30, "{updated} rows sent");
    assert_eq!(apply(&before, &msgs), after);
}

#[test]
fn a_page_scrolled_back_down_is_copied_bottom_first() {
    let mut e = engine();
    let before = page(20..H + 20);
    e.update_layer(1, Rect::new(0, 0, W, H), &before).unwrap();
    e.commit(0, 0).unwrap();
    let mut after = page(8..H + 8);
    for y in 60..80 {
        for x in 0..W {
            after[(y * W + x) as usize] = 0x0012_3456 ^ (x * 131 + y * 7);
        }
    }
    e.update_layer(1, Rect::new(0, 0, W, H), &after).unwrap();
    let msgs = e.commit(0, 0).unwrap();
    assert_eq!(apply(&before, &msgs), after);
}

/// Rows `rows` of a page whose rows repeat, three alike in a row, as a
/// list's stripes or a border do.
fn striped(rows: std::ops::Range<u32>) -> Vec<u32> {
    rows.flat_map(|y| (0..W).map(move |x| ((y / 3) * 7919 + x * 31) & 0x00ff_ffff))
        .collect()
}

/// What the scroll detection finds between `before` and `after`, whole.
fn found(before: &[u32], after: &[u32]) -> Vec<(Rect, u32)> {
    let whole = Rect::new(0, 0, W, H);
    super::detect_scroll(before, W, whole, after, whole)
}

#[test]
fn rows_that_repeat_and_stay_still_are_no_scroll() {
    // Five blocks of 20 rows alike, each block its own (table rows, the
    // columns of a border), stay still; the 20 rows below them change, but
    // move nowhere. Each block's rows matched the row above them, and
    // voted for a shift of one row.
    let still: Vec<u32> = (0..100)
        .flat_map(|y| (0..W).map(move |x| ((y / 20) * 0x0004_0201 + x * 0x0001_0101) & 0x00ff_ffff))
        .collect();
    let mut before = still.clone();
    before.extend(page(0..H - 100));
    let mut after = still;
    after.extend((0..(H - 100) * W).map(|i| i.wrapping_mul(2_654_435_761) >> 8));
    assert_eq!(found(&before, &after), []);
}

#[test]
fn rows_that_repeat_still_scroll_by_one_row_or_many() {
    for dy in [1u32, 10] {
        let before = striped(0..H);
        let after = striped(dy..H + dy);
        let copies = found(&before, &after);
        assert!(!copies.is_empty(), "by {dy}");
        // Each copy brings rows from `dy` rows below.
        for (src, dst) in copies {
            assert_eq!(src.y, dst + dy, "by {dy}");
        }
    }
}
