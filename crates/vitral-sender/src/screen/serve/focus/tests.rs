// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`].

use super::*;

fn motion(x: i32, y: i32) -> Message {
    Message::PointerMotion { output: 0, x, y }
}

const CLICK: Message = Message::PointerButton {
    button: 0x110,
    pressed: true,
};

/// The tiles of `r`, which starts and ends on tiles.
fn tiles_of(r: Rect) -> Vec<(u32, u32)> {
    (r.y / TILE..(r.y + r.h) / TILE)
        .flat_map(|row| (r.x / TILE..(r.x + r.w) / TILE).map(move |c| (c, row)))
        .collect()
}

#[test]
fn the_focus_is_around_the_pointer_and_decays() {
    let start = Instant::now();
    let mut focus = Focus::default();
    assert_eq!(focus.area(start), None);
    focus.input(&motion(1000, 500), start);
    assert_eq!(focus.area(start), Some(Rect::new(872, 372, 256, 256)));
    // Near the screen's corner, it starts at the edge.
    focus.input(&motion(10, 20), start);
    assert_eq!(focus.area(start), Some(Rect::new(0, 0, 138, 148)));
    // Small moves within it keep it.
    focus.input(&motion(100, 100), start);
    assert_eq!(focus.area(start), Some(Rect::new(0, 0, 138, 148)));
    let late = start + LASTS + Duration::from_millis(1);
    assert_eq!(focus.area(start + LASTS), Some(Rect::new(0, 0, 138, 148)));
    assert_eq!(focus.area(late), None);
}

#[test]
fn a_menu_opened_by_a_click_joins_the_focus_but_a_change_elsewhere_does_not() {
    let start = Instant::now();
    let mut focus = Focus::default();
    focus.input(&motion(1000, 500), start);
    focus.input(&CLICK, start);
    let square = Rect::new(872, 372, 256, 256);
    assert_eq!(focus.area(start), Some(square));
    // A menu below the click, 320 by 640, and a video far to the left.
    let menu = Rect::new(992, 512, 320, 640);
    let video = Rect::new(0, 0, 640, 480);
    let mut touched = tiles_of(menu);
    touched.extend(tiles_of(video));
    let at = start + Duration::from_millis(40);
    assert!(focus.growing(at).is_some());
    focus.grow(&touched, (2560, 1600));
    assert_eq!(focus.area(at), Some(square.union(menu)));
    // What changed of it is the menu and the square's tiles among them.
    assert_eq!(focus.changed(&touched), Some(menu));
    assert_eq!(focus.changed(&tiles_of(video)), None);
    // Past the moment after the click, it no longer grows.
    assert!(focus
        .growing(start + GROWS + Duration::from_millis(1))
        .is_none());
}

#[test]
fn a_change_too_large_to_answer_the_hand_leaves_the_focus_as_it_was() {
    let start = Instant::now();
    let mut focus = Focus::default();
    let finger = Message::Touch {
        output: 0,
        id: 1,
        phase: touch::DOWN,
        x: 1000,
        y: 500,
        size: 0,
    };
    focus.input(&finger, start);
    let square = Rect::new(872, 372, 256, 256);
    // A page shown: the whole screen changed.
    focus.grow(&tiles_of(Rect::new(0, 0, 2560, 1600)), (2560, 1600));
    assert_eq!(focus.area(start), Some(square));
}

#[test]
fn typing_puts_the_focus_at_the_text_cursor() {
    let start = Instant::now();
    let mut focus = Focus::default();
    focus.input(&motion(100, 100), start);
    focus.caret(Some((1500, 900, 2, 20)));
    focus.input(
        &Message::Key {
            key: 30,
            pressed: true,
        },
        start,
    );
    assert_eq!(focus.area(start), Some(Rect::new(1373, 782, 256, 256)));
    // Without a text cursor known, it stays where the pointer is.
    let mut focus = Focus::default();
    focus.input(&motion(1000, 500), start);
    focus.input(
        &Message::Text {
            text: "a".to_owned(),
        },
        start,
    );
    assert_eq!(focus.area(start), Some(Rect::new(872, 372, 256, 256)));
}

#[test]
fn scrolling_has_no_focus_until_a_click() {
    let start = Instant::now();
    let mut focus = Focus::default();
    focus.input(&motion(1000, 500), start);
    focus.input(
        &Message::PointerAxis {
            horizontal: 0,
            vertical: 120,
        },
        start,
    );
    assert_eq!(focus.area(start), None);
    // The pointer moving as the wheel turns brings none back.
    focus.input(&motion(1010, 500), start);
    assert_eq!(focus.area(start), None);
    focus.input(&CLICK, start);
    assert!(focus.area(start).is_some());
    // A finger that moves away from where it touched scrolls.
    let finger = |phase, x| Message::Touch {
        output: 0,
        id: 1,
        phase,
        x,
        y: 500,
        size: 0,
    };
    let mut focus = Focus::default();
    focus.input(&finger(touch::DOWN, 1000), start);
    focus.input(&finger(touch::MOVE, 1004), start);
    assert!(focus.area(start).is_some());
    focus.input(&finger(touch::MOVE, 1040), start);
    assert_eq!(focus.area(start), None);
    // A scroll the engine found ends it too.
    focus.input(&CLICK, start);
    focus.scrolled(start);
    assert_eq!(focus.area(start), None);
}

#[test]
fn a_pen_brings_the_focus_where_it_draws() {
    let start = Instant::now();
    let mut focus = Focus::default();
    let stylus = |phase, x, y| Message::Pen {
        output: 0,
        phase,
        x,
        y,
        pressure: 9000,
        tilt_x: 0,
        tilt_y: 0,
        twist: 0,
        buttons: 0,
    };
    focus.input(&stylus(pen::HOVER, 1000, 500), start);
    assert_eq!(focus.area(start), Some(Rect::new(872, 372, 256, 256)));
    focus.input(&stylus(pen::DOWN, 10, 20), start);
    assert_eq!(focus.area(start), Some(Rect::new(0, 0, 138, 148)));
    // Going away leaves it where it drew.
    focus.input(&stylus(pen::OUT, 2000, 1000), start);
    assert_eq!(focus.area(start), Some(Rect::new(0, 0, 138, 148)));
}
