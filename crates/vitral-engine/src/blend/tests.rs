// SPDX-License-Identifier: AGPL-3.0-only
//! A screen dimmed behind a dialog fades on the receiver: exactly, or
//! roughly and then exactly once it settles.

use vitral_proto::{blend, caps, Encoding, Message, Rect};

use crate::Engine;

const W: u32 = 128;
const H: u32 = 128;

/// A screen of varied pixels: a gradient with detail.
fn screen() -> Vec<u32> {
    (0..W * H)
        .map(|i| {
            let (x, y) = (i % W, i / W);
            ((x * 2) << 16) | ((y * 2) << 8) | ((x * 7 + y * 13) % 200 + 20)
        })
        .collect()
}

fn engine() -> Engine {
    crate::testing::engine(caps::ALL, W, H)
}

/// Applies `msgs` to `pixels` as a receiver does; returns the rows of
/// pixels that travelled.
fn apply(pixels: &mut [u32], msgs: &[Message]) -> u32 {
    let mut rows = 0;
    for msg in msgs {
        match msg {
            Message::LayerBlend {
                rect, alpha, beta, ..
            } => {
                for y in rect.y..rect.y + rect.h {
                    for x in rect.x..rect.x + rect.w {
                        let p = &mut pixels[(y * W + x) as usize];
                        *p = blend(*p, *alpha, *beta);
                    }
                }
            }
            Message::LayerUpdate {
                rect,
                encoding,
                data,
                ..
            } => {
                let new =
                    vitral_codec::decode(*encoding, data, rect.area() as usize, rect.w).unwrap();
                for row in 0..rect.h {
                    let at = ((rect.y + row) * W + rect.x) as usize;
                    let from = (row * rect.w) as usize;
                    let (dst, src) = (
                        &mut pixels[at..at + rect.w as usize],
                        &new[from..from + rect.w as usize],
                    );
                    if *encoding == Encoding::Delta {
                        vitral_codec::add_differences(dst, src);
                    } else {
                        dst.copy_from_slice(src);
                    }
                }
                rows += rect.h;
            }
            _ => {}
        }
    }
    rows
}

/// The receiver after the first full picture.
fn started(e: &mut Engine) -> Vec<u32> {
    let mut shown = vec![0; (W * H) as usize];
    e.update_layer(1, Rect::new(0, 0, W, H), &screen()).unwrap();
    apply(&mut shown, &e.commit(0, 1_000_000).unwrap());
    shown
}

#[test]
fn a_screen_dimmed_exactly_fades_on_the_receiver_with_no_pixels() {
    let mut e = engine();
    let mut shown = started(&mut e);
    let dimmed: Vec<u32> = screen().iter().map(|&p| blend(p, 128, [0, 0, 0])).collect();
    e.update_layer(1, Rect::new(0, 0, W, H), &dimmed).unwrap();
    let msgs = e.commit(0, 1_016_000).unwrap();
    let blends = msgs
        .iter()
        .filter(|m| matches!(m, Message::LayerBlend { .. }))
        .count();
    assert_eq!(blends, 4);
    assert_eq!(apply(&mut shown, &msgs), 0);
    assert_eq!(shown, dimmed);
}

/// Dimmed by half in another arithmetic: a shade off here and there.
fn dimmed_elsewhere() -> Vec<u32> {
    screen()
        .iter()
        .map(|&p| {
            let half = |shift: u32| (((p >> shift) & 0xff) / 2) << shift;
            half(16) | half(8) | half(0)
        })
        .collect()
}

#[test]
fn a_rough_fade_goes_at_once_and_its_exact_pixels_once_it_settles() {
    let mut e = engine();
    e.set_rough(true);
    let mut shown = started(&mut e);
    let dimmed = dimmed_elsewhere();
    e.update_layer(1, Rect::new(0, 0, W, H), &dimmed).unwrap();
    let msgs = e.commit(0, 1_016_000).unwrap();
    assert!(msgs.iter().any(|m| matches!(m, Message::LayerBlend { .. })));
    assert_eq!(apply(&mut shown, &msgs), 0, "no pixels while it fades");
    assert_ne!(shown, dimmed, "a shade off here and there");
    // Not yet settled: nothing; settled: the exact pixels.
    assert!(!e.refine(1_030_000).unwrap());
    assert!(e.refine(1_080_000).unwrap());
    apply(&mut shown, &e.commit(0, 1_080_000).unwrap());
    assert_eq!(shown, dimmed);
}

#[test]
fn the_exact_pixels_after_a_rough_fade_go_as_a_delta() {
    let mut e = engine();
    e.accept_features(caps::more::DELTA).unwrap();
    e.set_rough(true);
    let mut shown = started(&mut e);
    let dimmed = dimmed_elsewhere();
    e.update_layer(1, Rect::new(0, 0, W, H), &dimmed).unwrap();
    apply(&mut shown, &e.commit(0, 1_016_000).unwrap());
    assert!(e.refine(1_080_000).unwrap());
    let msgs = e.commit(0, 1_080_000).unwrap();
    // A shade off here and there: differences of zero and one.
    assert!(msgs.iter().any(|m| matches!(
        m,
        Message::LayerUpdate {
            encoding: Encoding::Delta,
            ..
        }
    )));
    apply(&mut shown, &msgs);
    assert_eq!(shown, dimmed);
}

#[test]
fn without_roughness_a_fade_that_is_not_exact_goes_as_pixels() {
    let mut e = engine();
    let mut shown = started(&mut e);
    let dimmed = dimmed_elsewhere();
    e.update_layer(1, Rect::new(0, 0, W, H), &dimmed).unwrap();
    let msgs = e.commit(0, 1_016_000).unwrap();
    assert!(!msgs.iter().any(|m| matches!(m, Message::LayerBlend { .. })));
    apply(&mut shown, &msgs);
    assert_eq!(shown, dimmed);
}

#[test]
fn new_content_is_no_fade() {
    let mut e = engine();
    e.set_rough(true);
    let mut shown = started(&mut e);
    let other: Vec<u32> = (0..W * H)
        .map(|i| i.wrapping_mul(2_654_435_761) & 0x00ff_ffff)
        .collect();
    e.update_layer(1, Rect::new(0, 0, W, H), &other).unwrap();
    let msgs = e.commit(0, 1_016_000).unwrap();
    assert!(!msgs.iter().any(|m| matches!(m, Message::LayerBlend { .. })));
    apply(&mut shown, &msgs);
    assert_eq!(shown, other);
}

/// The pixels of `rect` in `pixels`, a layer `W` wide.
fn part(pixels: &[u32], rect: Rect) -> Vec<u32> {
    (rect.y..rect.y + rect.h)
        .flat_map(|y| {
            let at = (y * W + rect.x) as usize;
            pixels[at..at + rect.w as usize].iter().copied()
        })
        .collect()
}

#[test]
fn a_rough_tile_updated_in_part_still_gets_its_exact_pixels() {
    // The top of the screen fades roughly; the next update starts at row
    // 25, as a window's content does below its title: rows 0 to 24 of the
    // top tiles get their exact pixels once they settle all the same.
    let mut e = engine();
    e.set_rough(true);
    let mut shown = started(&mut e);
    let dimmed = dimmed_elsewhere();
    e.update_layer(1, Rect::new(0, 0, W, H), &dimmed).unwrap();
    apply(&mut shown, &e.commit(0, 1_016_000).unwrap());
    assert_ne!(shown, dimmed);
    let mut changed = dimmed.clone();
    changed[(40 * W + 5) as usize] ^= 0x00ff_ffff;
    let below = Rect::new(0, 25, W, H - 25);
    e.update_layer(1, below, &part(&changed, below)).unwrap();
    apply(&mut shown, &e.commit(0, 1_020_000).unwrap());
    assert!(
        e.is_rough(),
        "rows 0 to 24 still wait for their exact pixels"
    );
    assert!(e.refine(1_080_000).unwrap());
    apply(&mut shown, &e.commit(0, 1_080_000).unwrap());
    assert_eq!(shown, changed);
    assert!(!e.is_rough());
}

#[test]
fn a_rough_tile_sent_again_whole_is_exact() {
    // The sender's watch finds a tile behind the screen and sends it again:
    // the receiver is exact there at once, whatever waited.
    let mut e = engine();
    e.set_rough(true);
    let mut shown = started(&mut e);
    let dimmed = dimmed_elsewhere();
    e.update_layer(1, Rect::new(0, 0, W, H), &dimmed).unwrap();
    apply(&mut shown, &e.commit(0, 1_016_000).unwrap());
    let tile = Rect::new(64, 0, 64, 64);
    e.update_layer(1, tile, &part(&dimmed, tile)).unwrap();
    apply(&mut shown, &e.commit(0, 1_020_000).unwrap());
    assert_eq!(part(&shown, tile), part(&dimmed, tile));
}
