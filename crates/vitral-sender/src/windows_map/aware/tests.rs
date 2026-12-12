// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use super::super::tests::window;
use super::*;

/// A 640 by 480 screen, 20 by 15 tiles: a taskbar on top of the stack and
/// a browser below it.
fn desk(browser_x: i32) -> Vec<WindowRect> {
    vec![
        window(9, 0, 448, 640, 32),
        window(1, browser_x, 32, 448, 384),
    ]
}

fn map(list: &[WindowRect]) -> Map {
    Map::new(list, (640, 480), Rect::new(0, 0, 640, 480))
}

/// The tiles of `map` that owner `o` owns.
fn owned_by(map: &Map, o: u32) -> Vec<(u32, u32)> {
    (0..map.rows)
        .flat_map(|r| (0..map.columns).map(move |c| (c, r)))
        .filter(|&t| map.at(t) == o)
        .collect()
}

#[test]
fn a_window_that_changed_whole_in_its_place_is_one_scene_change() {
    let now = Instant::now();
    let list = desk(64);
    let map = map(&list);
    let mut aware = Aware::new("test");
    aware.rects = list.clone();
    let browser = owned_by(&map, 1);
    assert_eq!(browser.len(), 14 * 12);
    let none = vec![false; map.owner.len()];
    // A tab switched: all of the browser changed at once.
    let (kept, scene) = aware.filter((&map, &list), browser.clone(), (&none, false), now);
    assert_eq!(kept.len(), browser.len());
    assert_eq!(
        scene,
        Some(Scene {
            area: Rect::new(64, 32, 448, 384),
            entered: 168,
            owned: 168
        })
    );
    // The next look: its tiles show the video already, no scene again.
    let mut shown = none.clone();
    for &(c, r) in &browser {
        shown[(r * map.columns + c) as usize] = true;
    }
    let later = now + Duration::from_millis(16);
    let (_, scene) = aware.filter((&map, &list), browser.clone(), (&shown, false), later);
    assert_eq!(scene, None);
    // A third of it: no scene.
    let third: Vec<_> = browser.iter().copied().filter(|t| t.1 < 5).collect();
    let (_, scene) = aware.filter((&map, &list), third, (&none, false), later);
    assert_eq!(scene, None);
}

#[test]
fn a_window_that_moved_or_a_small_one_is_no_scene_change() {
    let now = Instant::now();
    let none = vec![false; 300];
    // Dragged: copies carry it, not a key frame.
    let mut aware = Aware::new("test");
    aware.rects = desk(64);
    let list = desk(96);
    let map = map(&list);
    let (_, scene) = aware.filter((&map, &list), owned_by(&map, 1), (&none, false), now);
    assert_eq!(scene, None);
    // A dialog of 3 by 3 tiles changed whole: too small for a key frame of
    // the whole layer, and too small a change for the video.
    let mut list = desk(64);
    list.insert(1, window(3, 128, 128, 96, 96));
    let map = self::map(&list);
    let mut aware = Aware::new("test");
    aware.rects = list.clone();
    let dialog = owned_by(&map, 1);
    assert_eq!(dialog.len(), 9);
    let (kept, scene) = aware.filter((&map, &list), dialog, (&none, false), now);
    assert_eq!((kept.len(), scene), (0, None));
}

#[test]
fn only_the_window_that_plays_shows_the_video() {
    let start = Instant::now();
    let list = desk(64);
    let map = map(&list);
    let none = vec![false; map.owner.len()];
    let mut aware = Aware::new("test");
    aware.rects = list.clone();
    // A film of 8 by 6 tiles plays in the browser; the taskbar's clock,
    // two tiles, changes once a second.
    let film: Vec<(u32, u32)> = (4..10).flat_map(|r| (6..14).map(move |c| (c, r))).collect();
    let clock = [(18, 14), (19, 14)];
    for frame in 0..90u32 {
        let now = start + Duration::from_millis(33) * frame;
        let mut touched = film.clone();
        if frame % 30 == 0 {
            touched.extend(clock);
        }
        let (kept, _) = aware.filter((&map, &list), touched, (&none, false), now);
        assert_eq!(kept, film, "frame {frame}");
    }
    // The film plays steadily: no tiles around what moves in it.
    let fence = aware.fence(&map, &list, start + Duration::from_secs(3));
    let (film_tile, beside) = ((4 * 20 + 6) as usize, (4 * 20 + 5) as usize);
    assert!(fence.joins(film_tile, beside));
    assert!(!fence.halo(film_tile, beside));
    // A second without a large change: it no longer plays, and a small
    // change of it goes exactly.
    let late = start + Duration::from_secs(5);
    aware.expire(late);
    let (kept, _) = aware.filter((&map, &list), vec![(8, 5)], (&none, false), late);
    assert!(kept.is_empty());
    assert!(aware.fence(&map, &list, late).halo(film_tile, beside));
}

#[test]
fn the_taskbar_and_the_desktop_never_play_and_a_thin_strip_does_not() {
    let start = Instant::now();
    // A 640 by 480 screen: a taskbar 64 pixels high, the shell's, at the
    // bottom; a window, and the desktop, the shell's too, behind all.
    let list = vec![
        window(9, 0, 416, 640, 64),
        window(1, 0, 0, 448, 384),
        window(7, -100, 0, 1000, 480),
    ];
    let map = map(&list);
    let none = vec![false; map.owner.len()];
    let mut aware = Aware::new("test");
    aware.rects = list.clone();
    aware.shell = vec![9, 7];
    // Its icons lit across all 40 tiles of the taskbar, as the pointer
    // passes, and a selection rectangle swept fast over the desktop,
    // even with a finger, frame after frame: all goes exactly.
    let taskbar = owned_by(&map, 0);
    let desktop = owned_by(&map, 2);
    assert!(taskbar.len() >= 40 && desktop.len() >= 40);
    for frame in 0..30u32 {
        let now = start + Duration::from_millis(33) * frame;
        let mut touched = taskbar.clone();
        touched.extend(&desktop);
        let drag = frame % 2 == 0;
        let (kept, scene) = aware.filter((&map, &list), touched, (&none, drag), now);
        assert_eq!((kept, scene), (Vec::new(), None), "frame {frame}");
    }
    // A strip 3 tiles high across the window, as a progress bar: 42 tiles
    // that change, too thin to play.
    aware.shell.clear();
    let strip: Vec<(u32, u32)> = (4..7).flat_map(|r| (0..14).map(move |c| (c, r))).collect();
    let (kept, _) = aware.filter((&map, &list), strip, (&none, false), start);
    assert!(kept.is_empty());
    // The same tiles over 6 rows of the window: a film, which plays.
    let film: Vec<(u32, u32)> = (4..10).flat_map(|r| (0..7).map(move |c| (c, r))).collect();
    let (kept, _) = aware.filter((&map, &list), film.clone(), (&none, false), start);
    assert_eq!(kept, film);
}

#[test]
fn what_no_window_covers_never_plays() {
    // The desktop of a screen whose recorder lists no desktop window, as
    // GNOME's: a selection rectangle drawn there goes exactly.
    let list = vec![window(1, 0, 0, 320, 480)];
    let map = map(&list);
    let none = vec![false; map.owner.len()];
    let mut aware = Aware::new("test");
    let bare = owned_by(&map, 1);
    assert!(bare.len() >= 40);
    let (kept, scene) = aware.filter((&map, &list), bare, (&none, true), Instant::now());
    assert_eq!((kept, scene), (Vec::new(), None));
}

#[test]
fn a_band_a_finger_flicks_across_a_window_plays() {
    // A page flicked on a phone: 222 tiles over 3 rows of a window 996
    // pixels high, its first frames.
    assert!(super::large(222, (10, 12), 996));
    // A progress bar of 42 tiles over 3 rows still does not.
    assert!(!super::large(42, (4, 6), 480));
    // Nor a taskbar 84 pixels high, however wide.
    assert!(!super::large(240, (0, 2), 84));
}
