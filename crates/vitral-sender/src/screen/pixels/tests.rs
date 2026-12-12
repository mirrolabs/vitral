// SPDX-License-Identifier: AGPL-3.0-only

use super::*;
use vitral_video::ActiveTiles;

#[test]
fn copy_area_and_padded_match_for_contiguous_and_edge_rects() {
    let (w, h) = (4u32, 3u32);
    let screen: Vec<u32> = (1..=w * h).collect();
    let mut out = Vec::new();
    assert!(copy_area(&screen, w, Rect::new(0, 1, 4, 2), &mut out));
    assert_eq!(out, [5, 6, 7, 8, 9, 10, 11, 12]);
    assert!(copy_area(&screen, w, Rect::new(1, 0, 2, 2), &mut out));
    assert_eq!(out, [2, 3, 6, 7]);

    copy_padded(&screen, (w, h), Rect::new(0, 0, 4, 3), &mut out);
    assert_eq!(out, screen);
    copy_padded(&screen, (w, h), Rect::new(2, 1, 4, 3), &mut out);
    assert_eq!(out, [7, 8, 8, 8, 11, 12, 12, 12, 11, 12, 12, 12]);
}

#[test]
fn parallel_update_area_records_exact_bounds_and_rows() {
    let (w, h) = (512usize, 320usize);
    let mut screen = vec![0u32; w * h];
    let area = Rect::new(16, 10, 480, 300);
    let mut raw = vec![0u8; area.w as usize * area.h as usize * 4];
    // Change two corners inside the large parallelized dirty area.
    let set_px = |buf: &mut [u8], lx: usize, ly: usize, b: u8| {
        let i = (ly * area.w as usize + lx) * 4;
        buf[i] = b;
    };
    set_px(&mut raw, 4, 2, 0x77);
    set_px(&mut raw, 470, 290, 0x99);
    let mut rows = Vec::new();
    let changed = update_area(&raw, (area, 0), w, &mut screen, &mut rows, bgra);
    assert_eq!(changed, Some(Some(Rect::new(20, 12, 467, 289))));
    assert_eq!(rows[12], Some((20, 20)));
    assert_eq!(rows[300], Some((486, 486)));
    assert_eq!(rows[13], None);
    assert_eq!(screen[12 * w + 20], 0x77);
    assert_eq!(screen[300 * w + 486], 0x99);
}

#[test]
fn parallel_copy_padded_repeats_right_and_bottom_edges() {
    let (w, h) = (640u32, 360u32);
    let (pw, ph) = (656u32, 368u32);
    let screen: Vec<u32> = (0..w * h).collect();
    let mut out = Vec::new();
    copy_padded(&screen, (w, h), Rect::new(0, 0, pw, ph), &mut out);
    assert_eq!(out.len(), (pw * ph) as usize);
    for y in 0..ph {
        let src_y = y.min(h - 1);
        let row = &out[(y * pw) as usize..((y + 1) * pw) as usize];
        assert_eq!(row[0], src_y * w);
        assert_eq!(row[(w - 1) as usize], src_y * w + (w - 1));
        assert_eq!(row[(pw - 1) as usize], src_y * w + (w - 1));
    }
}

#[test]
fn diff_and_copy_row_matches_scalar_across_widths_formats_and_boundaries() {
    fn check_format<P: RowPixel>(pixel: P, scalar: fn(&[u8]) -> u32) {
        for width in [0usize, 1, 7, 15, 16, 17, 31, 32, 33, 64, 100, 2340] {
            // Arbitrary non-zero alpha bytes must never trigger false diffs.
            let mut raw = vec![0u8; width * 4];
            for x in 0..width {
                raw[x * 4] = (x.wrapping_mul(13) & 0xff) as u8;
                raw[x * 4 + 1] = (x.wrapping_mul(29) & 0xff) as u8;
                raw[x * 4 + 2] = (x.wrapping_mul(47) & 0xff) as u8;
                raw[x * 4 + 3] = ((x * 7 + 1) & 0xff) as u8;
            }
            let base: Vec<u32> = raw.chunks_exact(4).map(scalar).collect();
            let mut same = base.clone();
            assert_eq!(diff_and_copy_row(&mut same, &raw, pixel), None);
            assert_eq!(same, base);

            if width == 0 {
                continue;
            }
            // Test single-pixel and span mutations across block/tail boundaries.
            let probes = [
                (0, 0),
                (width - 1, width - 1),
                (width / 2, width / 2),
                (0, width - 1),
                (15.min(width - 1), 16.min(width - 1)),
                (width.saturating_sub(3), width - 1),
            ];
            for (lo, hi) in probes {
                let mut mutated = raw.clone();
                mutated[lo * 4] ^= 0x55;
                mutated[hi * 4 + 2] ^= 0xaa;
                mutated[lo * 4 + 3] = 0xff;
                let mut fast = base.clone();
                let got = diff_and_copy_row(&mut fast, &mutated, pixel);
                assert_eq!(got, Some((lo, hi)), "width={width} lo={lo} hi={hi}");
                let expected: Vec<u32> = mutated.chunks_exact(4).map(scalar).collect();
                assert_eq!(fast, expected);
            }
        }
    }
    check_format(Bgra, |p| u32::from_le_bytes([p[0], p[1], p[2], 0]));
    check_format(FnPixel(bgra), |p| u32::from_le_bytes([p[0], p[1], p[2], 0]));
    check_format(FnPixel(rgba), |p| u32::from_le_bytes([p[2], p[1], p[0], 0]));
}

#[test]
fn copy_padded_masked_updates_only_active_tiles_with_exact_edge_padding() {
    let (w, h) = (100u32, 68u32);
    let area = Rect::new(0, 0, 112, 80); // right + bottom edge padding (32px tiles -> 4x3)
    let old_screen = vec![0x0011_2233u32; (w * h) as usize];
    let new_screen: Vec<u32> = (0..w * h).map(|i| 0x0040_0000 | i).collect();

    let mut base = Vec::new();
    copy_padded(&old_screen, (w, h), area, &mut base);
    let mut full = Vec::new();
    copy_padded(&new_screen, (w, h), area, &mut full);

    let shown = [
        false, true, false, true, // touches right-padded edge tile
        false, false, false, false, // skipped row
        true, false, false, true, // touches bottom-right padded corner tile
    ];
    let mask = ActiveTiles {
        tile: 32,
        columns: 4,
        rows: 3,
        shown: &shown,
    };
    let mut masked = base.clone();
    copy_padded_masked(&new_screen, (w, h), area, mask, &mut masked);
    for y in 0..area.h as usize {
        for x in 0..area.w as usize {
            let active = shown[(y / 32) * 4 + (x / 32)];
            let expected = if active {
                full[y * area.w as usize + x]
            } else {
                base[y * area.w as usize + x]
            };
            assert_eq!(
                masked[y * area.w as usize + x],
                expected,
                "mismatch at ({x}, {y}) active={active}"
            );
        }
    }

    // Empty `out` falls back to a full padded copy.
    let mut empty = Vec::new();
    copy_padded_masked(&new_screen, (w, h), area, mask, &mut empty);
    assert_eq!(empty, full);
}
