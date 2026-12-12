// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use super::*;

pub(crate) fn window(id: u64, x: i32, y: i32, width: u32, height: u32) -> WindowRect {
    WindowRect {
        id,
        x,
        y,
        width,
        height,
    }
}

#[test]
fn a_tile_belongs_to_the_topmost_window_that_covers_half_of_it() {
    // 10 by 5 tiles. A menu at 72,32 (96x64) above a window over all of it.
    let windows = [window(2, 72, 32, 96, 64), window(1, 0, 0, 320, 160)];
    let map = Map::new(&windows, (320, 160), Rect::new(0, 0, 320, 160));
    assert_eq!((map.columns, map.rows), (10, 5));
    // Column 2 (64 to 96): the menu covers 24 of its 32 columns.
    assert_eq!(map.at((2, 1)), 0);
    assert_eq!(map.at((4, 2)), 0);
    // Column 5 (160 to 192): the menu covers 8 of 32, the window below
    // the rest: no window owns it.
    assert_eq!(map.at((5, 1)), MIXED);
    // Row 3 (96 to 128): the menu ends at 96.
    assert_eq!(map.at((3, 3)), 1);
    assert_eq!(map.at((9, 4)), 1);
    assert_eq!(map.owned, [6, 42, 0]);
}

#[test]
fn the_desktop_owns_what_no_window_covers_and_nothing_owns_past_the_screen() {
    // A screen of 330 by 170: a layer of 336 by 176, 11 by 6 tiles.
    let windows = [window(1, -40, 20, 100, 60)];
    let map = Map::new(&windows, (330, 170), Rect::new(0, 0, 336, 176));
    assert_eq!((map.columns, map.rows), (11, 6));
    // Reaching past the left edge: its part on the screen counts.
    assert_eq!(map.at((0, 0)), MIXED, "12 of its 32 rows: less than half");
    assert_eq!(map.at((0, 1)), 0);
    assert_eq!(map.at((1, 1)), 0);
    assert_eq!(map.at((2, 1)), 1, "the window ends at 60");
    // The last column and row are partly on the screen: the desktop's.
    assert_eq!(map.at((10, 5)), 1);
    assert_eq!(map.at((11, 0)), MIXED, "past the grid");
    let off = Map::new(&[], (300, 100), Rect::new(0, 0, 336, 112));
    assert_eq!(off.at((10, 0)), MIXED, "past the screen");
    assert_eq!(off.at((9, 3)), 0, "the screen's last row and column");
}

#[test]
fn a_fence_joins_tiles_of_one_window_and_lets_a_halo_in_where_it_says() {
    let fence = Fence::new(vec![0, 0, 1, MIXED], vec![true, false, true, false]);
    assert!(fence.joins(0, 1));
    assert!(!fence.joins(1, 2));
    assert!(!fence.joins(3, 3), "a mixed tile joins nothing");
    assert!(fence.halo(1, 0));
    assert!(!fence.halo(0, 1), "a window that plays lets no halo in");
    assert!(Fence::default().joins(0, 9) && Fence::default().halo(0, 9));
    assert!(fence.fits(4) && !fence.fits(5) && Fence::default().fits(5));
}
