// SPDX-License-Identifier: AGPL-3.0-only
//! The cursor: shapes passed to the application, the sender's cursor blended
//! on present, a local cursor left out of the picture and of its sum.

use super::*;

#[test]
fn cursor_shapes_are_passed_to_the_application() {
    let mut r = receiver();
    assert_eq!(
        r.handle(Message::CursorShape {
            name: "text".into()
        }),
        Ok(Some(Event::CursorShape {
            name: "text".into()
        }))
    );
}

#[test]
fn cursor_is_blended_on_present_only() {
    let mut r = receiver();
    r.handle(Message::CursorImage {
        width: 1,
        height: 1,
        hot_x: 0,
        hot_y: 0,
        pixels: vec![0xffff_ffff],
    })
    .unwrap();
    r.handle(Message::CursorMove {
        output: 0,
        x: 1,
        y: 1,
        visible: true,
    })
    .unwrap();
    let mut frame = Vec::new();
    assert_eq!(r.present(0, &mut frame), Some((4, 3)));
    assert_eq!(frame[4 + 1], 0x00ff_ffff);
    assert_eq!(r.output(0).unwrap().pixels[4 + 1], 0);
    assert_eq!(blend_straight(0x80ff_ffff, 0), 0x0080_8080);
    // What the receiver says it shows leaves the cursor out, as the sender
    // records the picture without it.
    let picture = r.output(0).unwrap().pixels.clone();
    assert_eq!(r.picture_hash(0), Some(vitral_proto::picture_hash(picture)));
    assert_ne!(r.picture_hash(0), Some(vitral_proto::picture_hash(frame)));
    assert_eq!(r.picture_hash(9), None);
}

#[test]
fn a_local_cursor_is_left_out_of_the_picture() {
    let mut r = receiver();
    assert_eq!(r.cursor_image(), None);
    r.handle(Message::CursorImage {
        width: 2,
        height: 1,
        hot_x: 1,
        hot_y: 0,
        pixels: vec![0xff11_2233, 0x8000_0000],
    })
    .unwrap();
    let image = r.cursor_image().unwrap();
    assert_eq!(
        (image.width, image.height, image.hot_x, image.serial),
        (2, 1, 1, 1)
    );
    assert_eq!(image.pixels, &[0xff11_2233, 0x8000_0000]);
    r.handle(Message::CursorMove {
        output: 0,
        x: 1,
        y: 1,
        visible: true,
    })
    .unwrap();
    r.take_damage(0);

    // Shown by the application: out of the picture, which changes there.
    r.set_cursor_local(true);
    assert_eq!(r.take_damage(0), Some(Rect::new(0, 1, 2, 1)));
    let mut frame = Vec::new();
    r.present(0, &mut frame);
    assert_eq!(frame[4], 0);
    // Moving it now changes nothing on screen.
    r.handle(Message::CursorMove {
        output: 0,
        x: 3,
        y: 2,
        visible: true,
    })
    .unwrap();
    assert_eq!(r.take_damage(0), None);
    assert_eq!(r.cursor_drawn_at(0), None);
    assert_eq!(r.cursor_at(0), Some((2, 2)));
    // Back in the picture, where it is now.
    r.set_cursor_local(false);
    assert_eq!(r.take_damage(0), Some(Rect::new(2, 2, 2, 1)));
    r.present(0, &mut frame);
    assert_eq!(frame[2 * 4 + 2], 0x0011_2233);
    // An application drawing the cursor on the GPU keeps `cursor_local` true
    // while still asking to compose the cursor when comparing what is shown.
    r.set_cursor_local(true);
    r.present_with_cursor(0, true, &mut frame);
    assert_eq!(frame[2 * 4 + 2], 0x0011_2233);
    r.present_with_cursor(0, false, &mut frame);
    assert_eq!(frame[2 * 4 + 2], 0);
    // A new picture is counted.
    r.handle(Message::CursorImage {
        width: 1,
        height: 1,
        hot_x: 0,
        hot_y: 0,
        pixels: vec![0],
    })
    .unwrap();
    assert_eq!(r.cursor_image().unwrap().serial, 2);
}

#[test]
fn a_fine_cursor_is_drawn_at_its_size_and_given_whole() {
    let mut r = receiver();
    r.handle(Message::CursorDensity { density: 2 }).unwrap();
    // A 4 by 4 cursor for a 2 by 2 one: white on the left, clear on the
    // right, its hot spot at (3, 2).
    let pixels: Vec<u32> = (0..16)
        .map(|i| if i % 4 < 2 { 0xffff_ffff } else { 0 })
        .collect();
    r.handle(Message::CursorImage {
        width: 4,
        height: 4,
        hot_x: 3,
        hot_y: 2,
        pixels: pixels.clone(),
    })
    .unwrap();
    let image = r.cursor_image().unwrap();
    assert_eq!((image.width, image.height, image.density), (4, 4, 2));
    assert_eq!((image.hot_x, image.hot_y), (3, 2));
    assert_eq!(image.pixels, pixels.as_slice());
    // In the output it stands 2 by 2, its hot spot at (1, 1).
    r.handle(Message::CursorMove {
        output: 0,
        x: 2,
        y: 1,
        visible: true,
    })
    .unwrap();
    assert_eq!(r.cursor_at(0), Some((1, 0)));
    let mut frame = Vec::new();
    r.present(0, &mut frame).unwrap();
    assert_eq!(&frame[1..3], &[0x00ff_ffff, 0]);
    // Back to the output's own size.
    r.handle(Message::CursorDensity { density: 1 }).unwrap();
    r.handle(Message::CursorImage {
        width: 1,
        height: 1,
        hot_x: 0,
        hot_y: 0,
        pixels: vec![0xff00_0000],
    })
    .unwrap();
    assert_eq!(r.cursor_image().unwrap().density, 1);
}

#[test]
fn a_fine_cursor_must_be_agreed() {
    let mut r = connected_with_caps(Receiver::default(), caps::ALL & !caps::CURSOR_DENSITY);
    assert!(r.handle(Message::CursorDensity { density: 2 }).is_err());
}

#[test]
fn cursor_lane_requires_negotiation_and_emits_key() {
    let key = [0x33u8; 32];
    let mut no_dg = connected_with_caps(Receiver::default(), caps::ALL);
    assert!(matches!(
        no_dg.handle(Message::CursorLane { key }),
        Err(ReceiverError::NotNegotiated("cursor-datagrams"))
    ));
    let mut with_dg =
        connected_with_caps(Receiver::with_caps(Limits::default(), caps::ALL), caps::ALL);
    assert_eq!(
        with_dg.handle(Message::CursorLane { key }).unwrap(),
        Some(Event::CursorLane { key })
    );
}
