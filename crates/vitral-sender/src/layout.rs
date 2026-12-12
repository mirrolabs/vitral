// SPDX-License-Identifier: AGPL-3.0-only
//! Where a monitor added for a receiver goes on the desktop: to the right of
//! the monitors already there, top-aligned with the rightmost one, while the
//! monitor that was primary stays primary and every other monitor stays
//! where it was. A desktop that adds a monitor may put it elsewhere, or make
//! it primary, which moves the user's own screen and everything on it.
//!
//! A monitor added for a device is landscape, whichever way the device is
//! held when it connects ([`landscape`]).
//!
//! Plain arithmetic on rectangles, so that it is tested without a desktop;
//! `gnome/placement.rs` reads GNOME's configuration and reports a monitor
//! that is not where this puts it.

/// One monitor on the desktop, in the desktop's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    /// Connector name, such as `eDP-1`.
    pub connector: String,
    pub x: i32,
    pub y: i32,
    /// Size on the desktop: the mode's, divided by the scale where the
    /// desktop lays monitors out in logical pixels, turned where rotated.
    pub width: i32,
    pub height: i32,
    pub primary: bool,
}

impl Screen {
    fn right(&self) -> i32 {
        self.x + self.width
    }
}

/// The size of the monitor to add for a device whose screen is `size`
/// pixels: landscape, its longer side as its width, however the device is
/// held.
///
/// A phone is held upright to scan the computer's code, and a monitor wider
/// than high suits a desktop's windows; the monitor keeps that size when
/// the device turns, and the device fits the picture to its screen. A
/// square screen keeps its size. Both sides keep the limits the receiver's
/// `ScreenSize` was checked against (spec §5.16): only their order changes.
pub fn landscape(size: (u32, u32)) -> (u32, u32) {
    (size.0.max(size.1), size.0.min(size.1))
}

/// The desktop with `added` placed to the right of the others and the
/// primary monitor of `before` primary again. `screens` is the desktop as it
/// is now, `added` among them; `before` lists the connectors and the primary
/// one from before the monitor was added. Returns `None` when nothing needs
/// to change.
pub fn place_added(
    screens: &[Screen],
    added: &str,
    before_primary: Option<&str>,
) -> Option<Vec<Screen>> {
    let others: Vec<&Screen> = screens.iter().filter(|s| s.connector != added).collect();
    let new = screens.iter().find(|s| s.connector == added)?;
    let rightmost = others.iter().max_by_key(|s| (s.right(), -s.y))?;
    let primary = before_primary
        .filter(|p| others.iter().any(|s| s.connector == *p))
        .or_else(|| {
            others
                .iter()
                .find(|s| s.primary)
                .map(|s| s.connector.as_str())
        })
        .unwrap_or(&rightmost.connector)
        .to_owned();
    let mut placed: Vec<Screen> = others
        .iter()
        .map(|s| Screen {
            primary: s.connector == primary,
            ..(*s).clone()
        })
        .collect();
    placed.push(Screen {
        x: rightmost.right(),
        y: rightmost.y,
        primary: false,
        ..new.clone()
    });
    normalise(&mut placed);
    let mut now = screens.to_vec();
    normalise(&mut now);
    let key = |s: &Screen| (s.connector.clone(), s.x, s.y, s.primary);
    let mut a: Vec<_> = now.iter().map(key).collect();
    let mut b: Vec<_> = placed.iter().map(key).collect();
    a.sort();
    b.sort();
    (a != b).then_some(placed)
}

/// Moves the layout so that its top-left corner is at (0, 0), as desktops
/// expect.
fn normalise(screens: &mut [Screen]) {
    let min_x = screens.iter().map(|s| s.x).min().unwrap_or(0);
    let min_y = screens.iter().map(|s| s.y).min().unwrap_or(0);
    for s in screens {
        s.x -= min_x;
        s.y -= min_y;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_monitor_for_a_device_is_landscape_however_it_is_held() {
        // A phone held upright, as it scans the code, and on its side.
        assert_eq!(landscape((1080, 2340)), (2340, 1080));
        assert_eq!(landscape((2340, 1080)), (2340, 1080));
        // A tablet upright.
        assert_eq!(landscape((1600, 2560)), (2560, 1600));
        // Square: as it is.
        assert_eq!(landscape((1000, 1000)), (1000, 1000));
        // The protocol's limits, 1 to 16384 a side, are kept.
        assert_eq!(landscape((1, 16384)), (16384, 1));
        assert_eq!(landscape((16384, 16384)), (16384, 16384));
        assert_eq!(landscape((1, 1)), (1, 1));
    }

    fn screen(connector: &str, x: i32, y: i32, w: i32, h: i32, primary: bool) -> Screen {
        Screen {
            connector: connector.into(),
            x,
            y,
            width: w,
            height: h,
            primary,
        }
    }

    fn find<'a>(screens: &'a [Screen], connector: &str) -> &'a Screen {
        screens.iter().find(|s| s.connector == connector).unwrap()
    }

    #[test]
    fn an_added_monitor_on_the_left_moves_to_the_right() {
        // The desktop put the new monitor left of the laptop and made it
        // primary: the laptop's screen moved.
        let now = [
            screen("Meta-1", 0, 0, 1920, 1080, true),
            screen("eDP-1", 1920, 0, 1920, 1080, false),
        ];
        let placed = place_added(&now, "Meta-1", Some("eDP-1")).unwrap();
        assert_eq!(
            find(&placed, "eDP-1"),
            &screen("eDP-1", 0, 0, 1920, 1080, true)
        );
        assert_eq!(
            find(&placed, "Meta-1"),
            &screen("Meta-1", 1920, 0, 1920, 1080, false)
        );
    }

    #[test]
    fn a_monitor_already_on_the_right_is_left_alone() {
        let now = [
            screen("eDP-1", 0, 0, 1920, 1080, true),
            screen("Meta-1", 1920, 0, 2048, 1536, false),
        ];
        assert_eq!(place_added(&now, "Meta-1", Some("eDP-1")), None);
    }

    #[test]
    fn other_monitors_keep_their_places() {
        // An external monitor above the laptop, and the added one below.
        let now = [
            screen("HDMI-1", 0, 0, 2560, 1440, false),
            screen("eDP-1", 320, 1440, 1920, 1080, true),
            screen("Meta-1", 320, 2520, 1280, 720, false),
        ];
        let placed = place_added(&now, "Meta-1", Some("eDP-1")).unwrap();
        assert_eq!(
            find(&placed, "HDMI-1"),
            &screen("HDMI-1", 0, 0, 2560, 1440, false)
        );
        assert_eq!(
            find(&placed, "eDP-1"),
            &screen("eDP-1", 320, 1440, 1920, 1080, true)
        );
        // Right of the rightmost monitor, top-aligned with it.
        assert_eq!(
            find(&placed, "Meta-1"),
            &screen("Meta-1", 2560, 0, 1280, 720, false)
        );
    }

    #[test]
    fn negative_coordinates_are_moved_to_zero() {
        let now = [
            screen("Meta-1", -1280, 0, 1280, 720, false),
            screen("eDP-1", 0, 0, 1920, 1080, true),
        ];
        let placed = place_added(&now, "Meta-1", None).unwrap();
        assert_eq!(
            find(&placed, "eDP-1"),
            &screen("eDP-1", 0, 0, 1920, 1080, true)
        );
        assert_eq!(
            find(&placed, "Meta-1"),
            &screen("Meta-1", 1920, 0, 1280, 720, false)
        );
    }

    #[test]
    fn an_unknown_monitor_changes_nothing() {
        let now = [screen("eDP-1", 0, 0, 1920, 1080, true)];
        assert_eq!(place_added(&now, "Meta-1", Some("eDP-1")), None);
    }
}
