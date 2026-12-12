// SPDX-License-Identifier: AGPL-3.0-only
//! An output that changes size during a session.

use super::*;

#[test]
fn an_output_takes_another_size_and_keeps_going() {
    let mut r = receiver();
    let layer = |r: &mut Receiver, width, height, pixel| {
        r.handle(Message::LayerCreate {
            layer: 1,
            output: 0,
            width,
            height,
        })
        .unwrap();
        r.handle(Message::LayerUpdate {
            layer: 1,
            rect: Rect::new(0, 0, width, height),
            encoding: Encoding::Raw,
            data: raw(&vec![pixel; (width * height) as usize]),
        })
        .unwrap();
        r.handle(Message::LayerPlace {
            layer: 1,
            x: 0,
            y: 0,
            z: 0,
            visible: true,
        })
        .unwrap();
    };
    layer(&mut r, 4, 3, 5);
    r.handle(Message::Commit {
        output: 0,
        seq: 1,
        sent_us: 0,
    })
    .unwrap();
    // The monitor turns upright: the output follows, its layer is made
    // again at its size, and the frames go on numbered as before.
    r.handle(Message::OutputConfig {
        output: 0,
        width: 3,
        height: 4,
        refresh_mhz: 60_000,
    })
    .unwrap();
    r.handle(Message::LayerDestroy { layer: 1 }).unwrap();
    layer(&mut r, 3, 4, 9);
    r.handle(Message::Commit {
        output: 0,
        seq: 2,
        sent_us: 0,
    })
    .unwrap();
    let o = r.output(0).unwrap();
    assert_eq!((o.width, o.height), (3, 4));
    assert!(o.pixels.iter().all(|&p| p == 9));
}

#[test]
fn whole_rows_are_presented_as_they_lie() {
    let mut r = receiver();
    let pixels: Vec<u32> = (0..12).collect();
    r.handle(Message::LayerCreate {
        layer: 1,
        output: 0,
        width: 4,
        height: 3,
    })
    .unwrap();
    r.handle(Message::LayerUpdate {
        layer: 1,
        rect: Rect::new(0, 0, 4, 3),
        encoding: Encoding::Raw,
        data: raw(&pixels),
    })
    .unwrap();
    r.handle(Message::LayerPlace {
        layer: 1,
        x: 0,
        y: 0,
        z: 0,
        visible: true,
    })
    .unwrap();
    r.handle(Message::Commit {
        output: 0,
        seq: 1,
        sent_us: 0,
    })
    .unwrap();
    r.set_cursor_local(true);
    let mut copied = Vec::new();
    for rows in [Rect::new(0, 1, 4, 2), Rect::new(0, 0, 4, 3)] {
        assert!(r.present_rect(0, rows, &mut copied));
        assert_eq!(r.present_rows(0, rows), Some(&copied[..]));
    }
    // Part of a row, a rectangle past the output or an unknown output: no.
    assert_eq!(r.present_rows(0, Rect::new(1, 0, 3, 1)), None);
    assert_eq!(r.present_rows(0, Rect::new(0, 2, 4, 2)), None);
    assert_eq!(r.present_rows(0, Rect::new(0, 0, 4, 0)), None);
    assert_eq!(r.present_rows(1, Rect::new(0, 0, 4, 1)), None);
    // A cursor drawn in the picture: copied with it, never as it lies.
    r.set_cursor_local(false);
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
        x: 0,
        y: 0,
        visible: true,
    })
    .unwrap();
    assert_eq!(r.present_rows(0, Rect::new(0, 0, 4, 3)), None);
}
