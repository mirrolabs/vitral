// SPDX-License-Identifier: AGPL-3.0-only
//! A menu opened over settled content and closed, then opened again, is
//! drawn from kept tiles; the receiver ends with exactly the sender's
//! pixels.

use vitral_proto::{caps, Message, Rect};

use crate::Engine;

const W: u32 = 256;
const H: u32 = 192;
/// A quarter of a second, and more.
const LATER: u64 = 300_000;

/// A desktop of distinct pixels.
fn desktop() -> Vec<u32> {
    (0..W * H)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 8) & 0x00ff_ffff)
        .collect()
}

/// `base` with a menu of other distinct pixels over 128 by 128 at (64, 64).
fn with_menu(base: &[u32]) -> Vec<u32> {
    let mut out = base.to_vec();
    for y in 64..192 {
        for x in 64..192 {
            out[(y * W + x) as usize] = (x * 131 + y * 977) & 0x00ff_ffff | 0x0040_0000;
        }
    }
    out
}

fn engine(receiver_caps: u32) -> Engine {
    crate::testing::engine(receiver_caps, W, H)
}

/// A receiver's layer and tiles, applying the messages as the spec says.
#[derive(Default)]
struct Receiver {
    pixels: Vec<u32>,
    slots: std::collections::HashMap<u16, (Rect, Vec<u32>)>,
}

impl Receiver {
    fn apply(&mut self, msgs: &[Message]) -> (usize, u32) {
        if self.pixels.is_empty() {
            self.pixels = vec![0; (W * H) as usize];
        }
        let (mut drawn, mut sent_rows) = (0, 0);
        for msg in msgs {
            match msg {
                Message::LayerUpdate {
                    rect,
                    encoding,
                    data,
                    ..
                } => {
                    let p = vitral_codec::decode(*encoding, data, rect.area() as usize, rect.w)
                        .unwrap();
                    for row in 0..rect.h {
                        let at = ((rect.y + row) * W + rect.x) as usize;
                        let from = (row * rect.w) as usize;
                        self.pixels[at..at + rect.w as usize]
                            .copy_from_slice(&p[from..from + rect.w as usize]);
                    }
                    sent_rows += rect.h;
                }
                Message::TileKeep { src, slot, .. } => {
                    let mut kept = Vec::new();
                    for row in src.y..src.y + src.h {
                        let at = (row * W + src.x) as usize;
                        kept.extend_from_slice(&self.pixels[at..at + src.w as usize]);
                    }
                    self.slots.insert(*slot, (*src, kept));
                }
                Message::TileDraw {
                    slot, dst_x, dst_y, ..
                } => {
                    let (src, kept) = &self.slots[slot];
                    for (row, line) in kept.chunks_exact(src.w as usize).enumerate() {
                        let at = ((dst_y + row as u32) * W + dst_x) as usize;
                        self.pixels[at..at + src.w as usize].copy_from_slice(line);
                    }
                    drawn += 1;
                }
                _ => {}
            }
        }
        (drawn, sent_rows)
    }
}

#[test]
fn a_menu_closed_and_reopened_is_drawn_from_kept_tiles() {
    let mut e = engine(caps::ALL);
    let mut r = Receiver::default();
    let all = Rect::new(0, 0, W, H);
    let (base, menu) = (desktop(), with_menu(&desktop()));
    let mut at = 1_000_000;
    let frame = |e: &mut Engine, r: &mut Receiver, pixels: &[u32], at: u64| {
        e.update_layer(1, all, pixels).unwrap();
        let msgs = e.commit(0, at).unwrap();
        let counts = r.apply(&msgs);
        assert_eq!(r.pixels, pixels, "the receiver shows the sender's pixels");
        counts
    };
    frame(&mut e, &mut r, &base, at);
    // The menu opens over the settled desktop: its tiles are sent, and the
    // desktop's are kept.
    at += LATER;
    let (drawn, opened) = frame(&mut e, &mut r, &menu, at);
    assert_eq!(drawn, 0);
    assert!(opened >= 128);
    // It closes: the desktop comes back from kept tiles, and the menu,
    // settled, is kept.
    at += LATER;
    let (drawn, rows) = frame(&mut e, &mut r, &base, at);
    assert_eq!(drawn, 4, "the four tiles under the menu");
    assert_eq!(rows, 0, "no pixels sent");
    // It opens again: drawn from kept tiles too.
    at += LATER;
    let (drawn, rows) = frame(&mut e, &mut r, &menu, at);
    assert_eq!(drawn, 4);
    assert_eq!(rows, 0);
}

#[test]
fn without_the_feature_or_settling_nothing_is_kept() {
    // A receiver that keeps no tiles gets pixels as before.
    let mut e = engine(caps::ALL & !caps::TILES);
    let all = Rect::new(0, 0, W, H);
    e.update_layer(1, all, &desktop()).unwrap();
    e.commit(0, 1_000_000).unwrap();
    e.update_layer(1, all, &with_menu(&desktop())).unwrap();
    let msgs = e.commit(0, 2_000_000).unwrap();
    assert!(!msgs.iter().any(|m| matches!(m, Message::TileKeep { .. })));
    // An animation's pictures, a frame apart, are not kept.
    let mut e = engine(caps::ALL);
    e.update_layer(1, all, &desktop()).unwrap();
    e.commit(0, 1_000_000).unwrap();
    e.update_layer(1, all, &with_menu(&desktop())).unwrap();
    e.commit(0, 1_016_000).unwrap();
    e.update_layer(1, all, &desktop()).unwrap();
    let msgs = e.commit(0, 1_032_000).unwrap();
    assert!(!msgs.iter().any(|m| matches!(m, Message::TileKeep { .. })));
}

#[test]
fn tiles_4k_keeps_past_1024_slots_without_eviction() {
    use super::TileCache;
    use vitral_proto::{TILE_SLOTS, TILE_SLOTS_4K};
    let mut cache = TileCache::default();
    let first = vec![1u32; 64];
    let first_hash = super::hash(&first);
    let slot0 = cache.store(first_hash, first.clone(), TILE_SLOTS_4K);
    assert_eq!(slot0, 0);
    // Store 1500 distinct tiles: past legacy 1024, yet slot 0 stays cached under 4096.
    for i in 1..1500u32 {
        let px = vec![i + 10; 64];
        let s = cache.store(super::hash(&px), px, TILE_SLOTS_4K);
        assert_eq!(s, i as u16);
    }
    assert_eq!(cache.find(first_hash, &first), Some(0));
    // Legacy limit wraps cleanly at 1024.
    let mut legacy = TileCache::default();
    for i in 0..=u32::from(TILE_SLOTS) {
        let px = vec![i + 100; 64];
        legacy.store(super::hash(&px), px, TILE_SLOTS);
    }
    assert_eq!(legacy.slots.len(), usize::from(TILE_SLOTS));
}
