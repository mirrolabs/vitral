// SPDX-License-Identifier: AGPL-3.0-only
//! Why the windows kept the tiles of one look out of the video, for the
//! log (`crate::screen::serve`'s decision log).

use super::{Aware, LARGE, LEAST_HEIGHT, LEAST_ROWS};
use crate::screen::WindowRect;

/// The window that owns most of the tiles of one look, and why the windows
/// kept them out of the video, if they did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Verdict {
    /// The window, if one owns them; none for the desktop no window
    /// covers, or for tiles mixed between windows.
    pub(crate) window: Option<u64>,
    /// Its class, where the recorder reads it.
    pub(crate) class: Option<String>,
    /// The rule that kept its tiles out; none if they may show the video.
    pub(crate) why: Option<String>,
}

impl Aware {
    /// The verdict on a look at `list`, from the tiles touched per owner
    /// (`count`, the rows they span, `spans`, and those of no owner,
    /// `mixed`) and the owners whose tiles were `allowed`.
    pub(super) fn judge(
        &self,
        list: &[WindowRect],
        (count, spans, mixed): (&[usize], &[(u32, u32)], usize),
        allowed: &[bool],
    ) -> Verdict {
        let most = (0..count.len()).max_by_key(|&o| count[o]);
        let Some(o) = most.filter(|&o| count[o] > 0 && count[o] >= mixed) else {
            return Verdict {
                why: (mixed > 0)
                    .then(|| "window-aware: the tiles are mixed between windows".into()),
                ..Verdict::default()
            };
        };
        let Some(w) = list.get(o) else {
            return Verdict {
                why: (!allowed[o]).then(|| "window-aware: no window owns the tiles".into()),
                ..Verdict::default()
            };
        };
        let class = self
            .classes
            .iter()
            .find(|c| c.id == w.id)
            .map(|c| c.class.clone());
        let why = if allowed[o] {
            None
        } else if self.shell.contains(&w.id) {
            Some(format!(
                "window-aware: shell window {}",
                class.as_deref().unwrap_or("?")
            ))
        } else {
            let rows = spans[o].1.saturating_sub(spans[o].0) + 1;
            Some(format!(
                "window-aware: window change not large: {} tiles over {rows} rows, \
                 the window {} px high ({LARGE} tiles, {LEAST_ROWS} rows and \
                 {LEAST_HEIGHT} px needed)",
                count[o], w.height
            ))
        };
        Verdict {
            window: Some(w.id),
            class,
            why,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use vitral_proto::Rect;

    use super::super::super::Map;
    use super::*;
    use crate::screen::WindowClass;

    fn window(id: u64, x: i32, y: i32, width: u32, height: u32) -> WindowRect {
        WindowRect {
            id,
            x,
            y,
            width,
            height,
        }
    }

    /// The verdict on tiles changed in the rectangle of tiles `area`
    /// (columns, rows), on a 640 by 480 screen with a taskbar, a menu and an
    /// app window.
    fn verdict_on(area: (u32, u32, u32, u32)) -> Verdict {
        let list = [
            window(1, 0, 448, 640, 32),
            window(2, 320, 64, 160, 128),
            window(3, 32, 32, 512, 384),
        ];
        let mut aware = Aware::new("test");
        aware.shell = vec![1];
        aware.classes = vec![
            WindowClass {
                id: 1,
                class: "Shell_TrayWnd".into(),
                shell: true,
            },
            WindowClass {
                id: 2,
                class: "#32768".into(),
                shell: false,
            },
        ];
        let map = Map::new(&list, (640, 480), Rect::new(0, 0, 640, 480));
        let (c0, r0, c1, r1) = area;
        let touched = (r0..r1)
            .flat_map(|r| (c0..c1).map(move |c| (c, r)))
            .collect();
        aware.filter((&map, &list), touched, (&[], false), Instant::now());
        aware.verdict
    }

    #[test]
    fn the_window_that_keeps_a_change_exact_is_named_with_its_rule() {
        let taskbar = verdict_on((0, 14, 20, 15));
        assert_eq!(taskbar.window, Some(1));
        assert_eq!(
            taskbar.why.as_deref(),
            Some("window-aware: shell window Shell_TrayWnd")
        );
        // The menu: 5 by 4 tiles, not large.
        let menu = verdict_on((10, 2, 15, 6));
        assert_eq!(menu.class.as_deref(), Some("#32768"));
        assert!(menu.why.unwrap().contains("not large: 20 tiles"));
        // Past the app window, on the desktop.
        let desktop = verdict_on((18, 0, 20, 14));
        assert_eq!(desktop.window, None);
        assert_eq!(
            desktop.why.as_deref(),
            Some("window-aware: no window owns the tiles")
        );
        // A large change of the app window may show the video.
        let app = verdict_on((2, 2, 9, 12));
        assert_eq!((app.window, app.why), (Some(3), None));
    }
}
