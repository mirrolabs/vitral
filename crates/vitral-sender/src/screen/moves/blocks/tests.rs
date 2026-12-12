// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`]: a window dragged on a screen, sent exactly, as one
//! copy, and in blocks, to a receiver whose picture must match the screen.

use vitral_engine::{Engine, EngineConfig, Placement};
use vitral_proto::{Message, Rect};
use vitral_receiver_core::Receiver;

use super::super::{copy_of, split, WindowRect};
use super::*;

const SIZE: (u32, u32) = (1280, 720);
const LAYER: u32 = 1;

/// A number from 0 to 255 for a pixel, with no pattern a codec finds.
fn noise(x: u32, y: u32) -> u32 {
    let mut h = x.wrapping_mul(0x9e37_79b9) ^ y.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    (h ^ (h >> 12)) & 0xff
}

/// The screen with a window of 480 by 320 at `at` over a photograph: a
/// page of text with a photograph of 240 by 160, and, if `mica`, a sidebar 160 pixels wide whose backdrop
/// shows what is behind it, blurred and tinted, so that it changes as the
/// window moves.
fn picture(at: (i32, i32), mica: bool) -> Vec<u32> {
    let (w, h) = SIZE;
    let mut out = vec![0u32; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let (wx, wy) = (x as i32 - at.0, y as i32 - at.1);
            let inside = (0..480).contains(&wx) && (0..320).contains(&wy);
            out[(y * w + x) as usize] = if !inside {
                noise(x, y) * 0x0001_0101
            } else if mica && wx < 160 {
                let behind = (x / 4 + y / 4) % 64;
                0x0040_4060 + behind * 0x0001_0101
            } else if (200..440).contains(&wx) && (40..200).contains(&wy) {
                let (px, py) = (wx as u32, wy as u32);
                noise(px, py) << 16 | noise(py, px) << 8 | noise(px + 7, py)
            } else if noise(wx as u32 / 2, wy as u32 / 2) < 24 && wy % 16 < 12 {
                0x0010_1010
            } else {
                0x00ff_ffff
            };
        }
    }
    out
}

fn cut(screen: &[u32], area: Rect) -> Vec<u32> {
    (area.y..area.y + area.h)
        .flat_map(|y| {
            let start = (y * SIZE.0 + area.x) as usize;
            screen[start..start + area.w as usize].iter().copied()
        })
        .collect()
}

/// How a moved window goes.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Way {
    Exact,
    Whole,
    Blocks,
}

/// The bytes of the frame that follows a window dragged from `from` to
/// `to` while the list says it went to `said`, and the copies made; the
/// receiver's picture must then be the screen's.
fn drag(from: (i32, i32), to: (i32, i32), said: (i32, i32), mica: bool, way: Way) -> (u64, usize) {
    let (w, h) = SIZE;
    let mut engine = Engine::new(EngineConfig::default());
    let mut receiver = Receiver::default();
    receiver.handle(engine.hello()).expect("hello");
    engine.accept_hello(&receiver.hello()).expect("hello");
    engine.add_output(0, w, h, 60_000).expect("output");
    engine.create_layer(LAYER, 0, w, h).expect("layer");
    let place = Placement {
        x: 0,
        y: 0,
        z: 0,
        visible: true,
    };
    engine.place_layer(LAYER, place).expect("place");
    let whole = Rect::new(0, 0, w, h);
    engine
        .update_layer(LAYER, whole, &picture(from, mica))
        .expect("first");
    for m in engine.commit(0, 0).expect("commit") {
        receiver.handle(m).expect("first frame");
    }
    let screen = picture(to, mica);
    let window = |(x, y): (i32, i32)| WindowRect {
        id: 7,
        x,
        y,
        width: 480,
        height: 320,
    };
    let moved = copy_of(&window(from), &window(said), SIZE).expect("a move");
    let tried = match way {
        Way::Exact => Vec::new(),
        Way::Whole => vec![moved],
        Way::Blocks => blocks(&[moved]),
    };
    let mut copied = Vec::new();
    for m in tried {
        let dst = Rect::new(m.dst_x, m.dst_y, m.src.w, m.src.h);
        let pixels = cut(&screen, dst);
        let copy = engine.copy_if_moved(LAYER, m.src, m.dst_x, m.dst_y, &pixels);
        if copy.expect("copy") {
            copied.push(dst);
        }
    }
    // What changed: where the window was and where it is.
    let area = Rect::new(0, 0, 480, 320);
    let at = |(x, y): (i32, i32)| Rect::new(x as u32, y as u32, 480, 320);
    let changed = Rect::new(at(from).x, at(from).y, area.w, area.h).union(at(to));
    for part in split(changed, &copied) {
        engine
            .update_layer(LAYER, part, &cut(&screen, part))
            .expect("update");
    }
    let messages = engine.commit(0, 0).expect("commit");
    let bytes = messages
        .iter()
        .map(|m| vitral_proto::encode(m).len() as u64)
        .sum();
    let copies = messages
        .iter()
        .filter(|m| matches!(m, Message::LayerCopy { .. }))
        .count();
    for m in messages {
        receiver.handle(m).expect("frame");
    }
    let mut shown = Vec::new();
    receiver.present(0, &mut shown);
    assert!(shown == screen, "{way:?}: the receiver shows the screen");
    (bytes, copies)
}

#[test]
fn a_dragged_window_goes_as_a_copy_and_what_it_uncovered() {
    let (from, to) = ((200, 150), (237, 171));
    let exact = drag(from, to, to, false, Way::Exact);
    let whole = drag(from, to, to, false, Way::Whole);
    let blocks = drag(from, to, to, false, Way::Blocks);
    eprintln!(
        "plain window, bytes and copies: exact {exact:?}, whole {whole:?}, blocks {blocks:?}"
    );
    assert_eq!(whole.1, 1);
    assert!(whole.0 * 3 < exact.0, "{whole:?} against {exact:?}");
    assert!(blocks.0 * 3 < exact.0, "{blocks:?} against {exact:?}");
}

#[test]
fn a_window_with_a_backdrop_is_copied_in_blocks() {
    let (from, to) = ((200, 150), (237, 171));
    let exact = drag(from, to, to, true, Way::Exact);
    let whole = drag(from, to, to, true, Way::Whole);
    let blocks = drag(from, to, to, true, Way::Blocks);
    eprintln!("mica window, bytes and copies: exact {exact:?}, whole {whole:?}, blocks {blocks:?}");
    assert_eq!(whole.1, 0, "the backdrop fails every row of the whole copy");
    assert!(blocks.1 >= 6, "the page's blocks are copied: {blocks:?}");
    assert!(blocks.0 * 2 < whole.0, "{blocks:?} against {whole:?}");
}

#[test]
fn a_wrong_geometry_falls_back_to_exact_pixels() {
    // The list says it moved by (37, 21); it moved by (5, 40).
    let (from, to, said) = ((200, 150), (205, 190), (237, 171));
    let exact = drag(from, to, to, false, Way::Exact);
    let wrong = drag(from, to, said, false, Way::Blocks);
    eprintln!("wrong geometry, bytes and copies: exact {exact:?}, blocks {wrong:?}");
    assert_eq!(wrong.1, 0, "no block matches where it is not");
}

#[test]
fn a_copy_is_cut_into_blocks_that_move_with_it() {
    let m = Moved {
        src: Rect::new(10, 20, 300, 140),
        dst_x: 5,
        dst_y: 60,
    };
    let cut = blocks(&[m]);
    // 3 columns (128, 128, 44) by 2 rows (128, 12): the last row is too low.
    assert_eq!(cut.len(), 3);
    assert_eq!(cut[0].src, Rect::new(10, 20, 128, 128));
    assert_eq!((cut[0].dst_x, cut[0].dst_y), (5, 60));
    assert_eq!(cut[2].src, Rect::new(266, 20, 44, 128));
    assert_eq!((cut[2].dst_x, cut[2].dst_y), (261, 60));
}
