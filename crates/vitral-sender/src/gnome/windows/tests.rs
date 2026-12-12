// SPDX-License-Identifier: AGPL-3.0-only

use std::collections::HashMap;

use zbus::zvariant::{OwnedValue, Value};

use super::*;

fn parameters(entries: &[(&str, (i32, i32))]) -> HashMap<String, OwnedValue> {
    entries
        .iter()
        .map(|&(key, pair)| {
            let value = OwnedValue::try_from(Value::from(pair)).expect("a pair is a value");
            (key.to_owned(), value)
        })
        .collect()
}

fn rect(id: u64, x: i32, y: i32, width: u32, height: u32) -> WindowRect {
    WindowRect {
        id,
        x,
        y,
        width,
        height,
    }
}

#[test]
fn the_stream_says_where_its_monitor_is() {
    let p = parameters(&[("position", (1280, 0)), ("size", (960, 540))]);
    assert_eq!(
        placement(&p, (1920, 1080)),
        Some(Placed {
            x: 1280,
            y: 0,
            width: 960,
            height: 540
        })
    );
    // Without a size, the monitor is as large as its picture.
    let p = parameters(&[("position", (-1920, 0))]);
    assert_eq!(
        placement(&p, (1920, 1080)),
        Some(Placed {
            x: -1920,
            y: 0,
            width: 1920,
            height: 1080
        })
    );
    // Without a position, or with no size, the monitor's place is unknown.
    assert_eq!(
        placement(&parameters(&[("size", (10, 10))]), (10, 10)),
        None
    );
    let empty = parameters(&[("position", (0, 0)), ("size", (0, 720))]);
    assert_eq!(placement(&empty, (1280, 720)), None);
    // A value of another type is not taken for a place.
    let mut odd = HashMap::new();
    odd.insert("position".to_owned(), OwnedValue::from(7u32));
    assert_eq!(placement(&odd, (1280, 720)), None);
}

#[test]
fn windows_are_placed_from_the_monitors_corner() {
    // A monitor right of a 1280-pixel-wide one, unscaled.
    let monitor = Placed {
        x: 1280,
        y: 0,
        width: 1024,
        height: 600,
    };
    let listed = [(7, 1380, 50, 400, 300), (3, 1280, 0, 1024, 600)];
    assert_eq!(
        on_monitor(&listed, monitor, (1024, 600)),
        [rect(7, 100, 50, 400, 300), rect(3, 0, 0, 1024, 600)]
    );
}

#[test]
fn a_scaled_monitor_has_its_windows_in_its_own_pixels() {
    // Shown at 200 %: 960x540 in the compositor's coordinates, 1920x1080
    // pixels in the picture.
    let monitor = Placed {
        x: 1280,
        y: 0,
        width: 960,
        height: 540,
    };
    let listed = [(1, 1290, 20, 300, 200)];
    assert_eq!(
        on_monitor(&listed, monitor, (1920, 1080)),
        [rect(1, 20, 40, 600, 400)]
    );
    // At 150 %, edges are rounded where they fall, so that two windows side
    // by side stay so.
    let monitor = Placed {
        x: 0,
        y: 0,
        width: 1280,
        height: 720,
    };
    let listed = [(1, 1, 1, 3, 3), (2, 4, 1, 3, 3)];
    let placed = on_monitor(&listed, monitor, (1920, 1080));
    assert_eq!(placed, [rect(1, 2, 2, 4, 4), rect(2, 6, 2, 5, 4)]);
    assert_eq!(placed[0].x + placed[0].width as i32, placed[1].x);
}

#[test]
fn only_the_windows_shown_on_the_monitor_are_kept_in_their_order() {
    let monitor = Placed {
        x: 0,
        y: 0,
        width: 1280,
        height: 720,
    };
    let listed = [
        (1, 1280, 0, 200, 200),  // on the monitor to the right
        (2, -100, -50, 300, 80), // partly off its top left corner
        (3, 100, 100, 0, 50),    // no size
        (4, -300, 0, 300, 100),  // touches its left edge, outside
        (5, 600, 300, 100, 100),
        (6, i32::MAX, i32::MAX, u32::MAX, u32::MAX),
    ];
    assert_eq!(
        on_monitor(&listed, monitor, (1280, 720)),
        [rect(2, -100, -50, 300, 80), rect(5, 600, 300, 100, 100)]
    );
}
