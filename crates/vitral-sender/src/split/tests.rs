// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of [`super`]: where the receiver's messages go, the link's one
//! cursor, the screens remembered by device, and, with the video feature
//! that serves screens, a receiver of two screens served as two outputs of
//! one link by two screens of their own.

use vitral_proto::{Message, Screen};

use super::*;

fn screen(id: u16, width: u32, x: i32) -> Screen {
    Screen {
        id,
        width,
        height: 40,
        scale: 100,
        x,
        y: 0,
    }
}

#[test]
fn messages_go_to_the_part_they_are_for() {
    let outputs = [4, 9, 2];
    let mut typing = 0;
    let to = |msg: Message, typing: &mut usize| destination(&msg, &outputs, typing);
    let ack = |output| Message::Ack {
        output,
        seq: 1,
        sent_us: 0,
    };
    assert_eq!(to(ack(9), &mut typing), 1);
    assert_eq!(to(ack(2), &mut typing), 2);
    // An output no part has goes to the main one, whose engine refuses it.
    assert_eq!(to(ack(7), &mut typing), 0);
    assert_eq!(
        to(Message::VideoKeyframeRequest { layer: 2 }, &mut typing),
        0
    );
    let second = LAYERS + 2;
    assert_eq!(
        to(Message::VideoKeyframeRequest { layer: second }, &mut typing),
        1
    );
    let far = LAYERS * 7;
    assert_eq!(
        to(Message::VideoKeyframeRequest { layer: far }, &mut typing),
        0
    );
    // Keys go where the pointer last moved.
    let key = || Message::Key {
        key: 30,
        pressed: true,
    };
    assert_eq!(to(key(), &mut typing), 0);
    let motion = Message::PointerMotion {
        output: 2,
        x: 1,
        y: 1,
    };
    assert_eq!(to(motion, &mut typing), 2);
    assert_eq!(to(key(), &mut typing), 2);
    assert_eq!(
        to(
            Message::PointerAxis {
                horizontal: 0,
                vertical: 120
            },
            &mut typing
        ),
        2
    );
    assert_eq!(to(Message::AudioWant { play: true }, &mut typing), 0);
    // A pen goes to the screen it is over, and keys follow it there.
    let pen = Message::Pen {
        output: 9,
        phase: vitral_proto::pen::DOWN,
        x: 1,
        y: 1,
        pressure: 1,
        tilt_x: 0,
        tilt_y: 0,
        twist: 0,
        buttons: 0,
    };
    assert_eq!(to(pen, &mut typing), 1);
    assert_eq!(to(key(), &mut typing), 1);
    let screens = Message::Screens {
        screens: vec![screen(0, 64, 0)],
    };
    assert_eq!(to(screens, &mut typing), 0);
}

#[test]
fn the_cursor_shows_on_the_part_the_pointer_is_on() {
    let shown = Arc::new(Mutex::new(None));
    let part = |output| Part {
        output,
        cursor: Some(Arc::clone(&shown)),
        ..Part::default()
    };
    let (left, right) = (part(0), part(1));
    let moved = |output, visible| Message::CursorMove {
        output,
        x: 3,
        y: 4,
        visible,
    };
    let image = Message::CursorImage {
        width: 1,
        height: 1,
        hot_x: 0,
        hot_y: 0,
        pixels: vec![0],
    };
    assert!(left.passes(&moved(0, true)));
    // The other screen, which the pointer is not on, hides nothing.
    assert!(!right.passes(&moved(1, false)));
    assert!(!right.passes(&image));
    assert!(left.passes(&image));
    // The pointer goes to the other screen.
    assert!(right.passes(&moved(1, true)));
    assert!(!left.passes(&moved(0, false)));
    assert!(right.passes(&moved(1, false)));
    assert!(left.passes(&image));
    // A link in one piece sends all.
    assert!(Part::default().passes(&moved(0, false)));
}

#[test]
fn screens_announced_again_start_the_link_again_when_they_differ() {
    let one = [screen(0, 64, 0)];
    let two = [screen(0, 64, 0), screen(1, 32, 64)];
    assert!(!changed(&one, &one));
    assert!(!changed(&one, &[screen(0, 80, 0)]), "one screen resized");
    assert!(changed(&one, &two));
    assert!(changed(&two, &one));
    assert!(!changed(&two, &two));
    assert!(changed(&two, &[screen(0, 64, 0), screen(1, 48, 64)]));
}

#[test]
fn the_screens_of_a_device_are_remembered_by_place() {
    let mut extra: Extra<String> = Extra::default();
    let mut made = 0;
    let mut make = |name: &str| {
        made += 1;
        let name = name.to_owned();
        move || Ok(name)
    };
    let tablet = extra
        .screen_for("tablet", 1, make("tablet 1"))
        .unwrap()
        .clone();
    let again = extra
        .screen_for("tablet", 1, make("other"))
        .unwrap()
        .clone();
    assert_eq!((tablet.as_str(), again.as_str()), ("tablet 1", "tablet 1"));
    extra.screen_for("tablet", 2, make("tablet 2")).unwrap();
    extra.screen_for("board", 1, make("board 1")).unwrap();
    let mut of_tablet: Vec<&String> = extra.of("tablet").collect();
    of_tablet.sort();
    assert_eq!(of_tablet, ["tablet 1", "tablet 2"]);
    assert_eq!(extra.iter().count(), 3);
    assert_eq!(made, 4);
}

#[cfg(feature = "video")]
mod served;
