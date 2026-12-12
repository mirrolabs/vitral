// SPDX-License-Identifier: AGPL-3.0-only
//! What is decided of the windows a device may bring to its screen
//! (`crate::windows`) without the system, so that it is tested on every
//! system: which windows a user switches between, the name of a program
//! from its file, and where a window goes on a monitor.

/// A rectangle by its edges: left, top, right and bottom, the last two
/// past its last column and row, in the desktop's physical pixels.
pub type Edges = (i32, i32, i32, i32);

/// What the system says of a top-level window, for [`switchable`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Seen {
    /// Its extended style (`WS_EX_*`).
    pub ex_style: u32,
    /// It has an owner window: a dialog or a palette of another.
    pub owned: bool,
    /// Hidden by the desktop's composition: on another virtual desktop, or
    /// an app the system suspended.
    pub cloaked: bool,
    /// The length of its title.
    pub title: usize,
}

/// `WS_EX_TOOLWINDOW`: a palette, not in the taskbar nor Alt+Tab.
pub const TOOL_WINDOW: u32 = 0x0000_0080;
/// `WS_EX_APPWINDOW`: in the taskbar and Alt+Tab whatever else it is.
pub const APP_WINDOW: u32 = 0x0004_0000;
/// `WS_EX_NOACTIVATE`: never takes the foreground, as a keyboard on screen.
pub const NO_ACTIVATE: u32 = 0x0800_0000;

/// True if a visible window `seen` is one a user switches between with
/// Alt+Tab, as the taskbar shows them: titled, not cloaked, and either
/// marked as an application's window, or neither owned, a palette nor one
/// that never takes the foreground.
pub fn switchable(seen: Seen) -> bool {
    if seen.title == 0 || seen.cloaked {
        return false;
    }
    seen.ex_style & APP_WINDOW != 0
        || (!seen.owned && seen.ex_style & (TOOL_WINDOW | NO_ACTIVATE) == 0)
}

/// The name of a program from the path of its file: `WINWORD` for
/// `C:\Program Files\...\WINWORD.EXE`.
pub fn program_name(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    match file.rsplit_once('.') {
        Some((stem, ext)) if ext.eq_ignore_ascii_case("exe") => stem.to_owned(),
        _ => file.to_owned(),
    }
}

/// True for Vitral's own programs, whose windows are not listed.
pub fn is_vitral(program: &str) -> bool {
    program.to_ascii_lowercase().starts_with("vitral")
}

/// Where a window whose frame is `window` (left, top, right, bottom) goes
/// on a monitor whose work area is `work`: as large, or as large as the
/// area where it is larger, centred in it; as x, y, width and height.
pub fn centred(window: Edges, work: Edges) -> (i32, i32, i32, i32) {
    let side = |a: i32, b: i32| (i64::from(b) - i64::from(a)).max(1);
    let (area_w, area_h) = (side(work.0, work.2), side(work.1, work.3));
    let width = side(window.0, window.2).min(area_w);
    let height = side(window.1, window.3).min(area_h);
    let x = i64::from(work.0) + (area_w - width) / 2;
    let y = i64::from(work.1) + (area_h - height) / 2;
    let fit = |v: i64| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    (fit(x), fit(y), fit(width), fit(height))
}

/// True if a frame lies within a work area.
pub fn fits(window: Edges, work: Edges) -> bool {
    window.0 >= work.0 && window.1 >= work.1 && window.2 <= work.2 && window.3 <= work.3
}

/// Where each monitor of `monitors` (name, edges) goes for `primary` to be
/// the main display: its corner at the desktop's origin, every monitor
/// moved by as much, so that their arrangement stays; `None` if `primary`
/// is none of them.
pub fn primary_positions(
    monitors: &[(String, Edges)],
    primary: &str,
) -> Option<Vec<(String, i32, i32)>> {
    let (_, main) = monitors.iter().find(|(name, _)| name == primary)?;
    let moved = |v: i32, by: i32| v.saturating_sub(by);
    Some(
        monitors
            .iter()
            .map(|(name, e)| (name.clone(), moved(e.0, main.0), moved(e.1, main.1)))
            .collect(),
    )
}

/// The monitor, of `monitors` (name, left, top, right, bottom), that holds
/// the point `x`, `y`.
pub fn monitor_at(monitors: &[(String, Edges)], x: i32, y: i32) -> Option<&str> {
    monitors
        .iter()
        .find(|(_, r)| (r.0..r.2).contains(&x) && (r.1..r.3).contains(&y))
        .map(|(name, _)| name.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_windows_alt_tab_shows_are_switchable() {
        let main = Seen {
            title: 5,
            ..Seen::default()
        };
        assert!(switchable(main));
        assert!(!switchable(Seen { title: 0, ..main }), "untitled");
        assert!(
            !switchable(Seen {
                cloaked: true,
                ..main
            }),
            "cloaked"
        );
        assert!(
            !switchable(Seen {
                owned: true,
                ..main
            }),
            "a dialog"
        );
        let tool = Seen {
            ex_style: TOOL_WINDOW,
            ..main
        };
        assert!(!switchable(tool), "a palette");
        assert!(!switchable(Seen {
            ex_style: NO_ACTIVATE,
            ..main
        }));
        // Marked as an application's window: listed though owned.
        let app = Seen {
            ex_style: APP_WINDOW | TOOL_WINDOW,
            owned: true,
            ..main
        };
        assert!(switchable(app));
        assert!(!switchable(Seen {
            cloaked: true,
            ..app
        }));
    }

    #[test]
    fn a_program_is_named_by_its_file() {
        assert_eq!(
            program_name(r"C:\Program Files\Office\WINWORD.EXE"),
            "WINWORD"
        );
        assert_eq!(program_name(r"C:\Windows\explorer.exe"), "explorer");
        assert_eq!(program_name("odd"), "odd");
        assert!(is_vitral("Vitral"));
        assert!(is_vitral("vitral-windows"));
        assert!(!is_vitral("notepad"));
    }

    #[test]
    fn a_window_is_centred_and_kept_within_the_work_area() {
        // A 1280x1600 monitor at x 2560 without its 48-pixel taskbar.
        let work = (2560, 0, 3840, 1552);
        assert_eq!(centred((100, 100, 900, 700), work), (2800, 476, 800, 600));
        // Larger than the area: as large as it.
        assert_eq!(centred((-10, -10, 3000, 2000), work), (2560, 0, 1280, 1552));
        assert!(fits((2800, 476, 3600, 1076), work));
        assert!(!fits((2500, 476, 3600, 1076), work));
        // A frame upside down is taken as one pixel, not as a negative size.
        assert_eq!(centred((10, 10, 0, 0), work).2, 1);
    }

    #[test]
    fn the_main_display_goes_to_the_origin_and_the_others_with_it() {
        let monitors = vec![
            ("laptop".to_owned(), (0, 0, 1920, 1200)),
            ("tablet".to_owned(), (1920, 0, 4480, 1600)),
            ("above".to_owned(), (0, -1080, 1920, 0)),
        ];
        assert_eq!(
            primary_positions(&monitors, "tablet").unwrap(),
            [
                ("laptop".to_owned(), -1920, 0),
                ("tablet".to_owned(), 0, 0),
                ("above".to_owned(), -1920, -1080)
            ]
        );
        // Back: the laptop at the origin again, as it was.
        let moved = vec![
            ("laptop".to_owned(), (-1920, 0, 0, 1200)),
            ("tablet".to_owned(), (0, 0, 2560, 1600)),
        ];
        let back = primary_positions(&moved, "laptop").unwrap();
        assert_eq!(back[0], ("laptop".to_owned(), 0, 0));
        assert_eq!(back[1], ("tablet".to_owned(), 1920, 0));
        assert_eq!(primary_positions(&moved, "gone"), None);
    }

    #[test]
    fn the_monitor_at_a_point_is_found() {
        let monitors = vec![
            (r"\\.\DISPLAY1".to_owned(), (0, 0, 2560, 1600)),
            (r"\\.\DISPLAY7".to_owned(), (2560, 0, 3840, 1600)),
        ];
        assert_eq!(monitor_at(&monitors, 2600, 20), Some(r"\\.\DISPLAY7"));
        assert_eq!(monitor_at(&monitors, 0, 0), Some(r"\\.\DISPLAY1"));
        assert_eq!(monitor_at(&monitors, 3840, 0), None);
    }
}
