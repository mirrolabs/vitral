// SPDX-License-Identifier: AGPL-3.0-only
//! The windows a recorder lists with each picture of a simulated screen, in
//! stacking order, and what they let show the video, as
//! `crate::windows_map::Hook` has it for a receiver's layer.

use std::time::Instant;

use vitral_proto::Rect;

use super::{Latest, Report};
use crate::motion::TILE;
use crate::screen::{WindowClass, WindowRect};
use crate::video::SimTiles;
use crate::windows_map::Aware;

/// A window listed: where it is, its class, and whether it is a surface of
/// the shell that never shows the video.
pub(in crate::screen) type Window = (WindowRect, &'static str, bool);

/// What the recorder lists with picture `i`, topmost first, and what the
/// receiver sends at frame `i`, a key or a click.
pub(in crate::screen) struct Listed<'a> {
    pub windows: &'a dyn Fn(u32) -> Vec<Window>,
    pub input: &'a dyn Fn(u32) -> Option<vitral_proto::Message>,
}

/// One receiver's look at the windows, for a run with a list.
#[derive(Default)]
pub(super) struct Windows {
    aware: Option<Aware>,
}

impl Windows {
    /// Lists the windows of picture `i` at `now`, if the run has a list.
    pub(super) fn list(
        &mut self,
        latest: &Latest,
        listed: Option<&Listed<'_>>,
        i: u32,
        now: Instant,
    ) {
        let Some(listed) = listed else {
            return;
        };
        self.aware.get_or_insert_with(|| Aware::new("sim"));
        let (rects, classes) = (listed.windows)(i)
            .into_iter()
            .map(|(rect, class, shell)| {
                let class = WindowClass {
                    id: rect.id,
                    class: class.into(),
                    shell,
                };
                (rect, class)
            })
            .unzip();
        latest.set_stacked_windows_at(rects, classes, now);
    }

    /// The tiles of `touched` that may show the video on a screen of
    /// `size`, as the windows decide, the layer's `tiles` fenced by them;
    /// all of them without a list. Tiles show the video only while the
    /// layer `shows`.
    pub(super) fn filter(
        &mut self,
        latest: &Latest,
        size: (u32, u32),
        touched: Vec<(u32, u32)>,
        (tiles, shows): (&mut SimTiles, bool),
        now: Instant,
    ) -> Vec<(u32, u32)> {
        let Some(aware) = &mut self.aware else {
            return touched;
        };
        let grid = Rect::new(0, 0, size.0, size.1);
        let Some((map, list, fence)) = aware.look(latest.windows(), size, grid, now) else {
            tiles.fence(Default::default());
            return touched;
        };
        tiles.fence(fence);
        let shown: Vec<bool> = tiles.mask().iter().map(|&s| s && shows).collect();
        let drag = latest.dragging();
        aware.filter((&map, &list), touched, (&shown, drag), now).0
    }
}

/// A rectangle of the screen: left, top, right and bottom.
pub(in crate::screen) type Area = (u32, u32, u32, u32);

/// What a run showed on a screen `width` wide: of the looks at frames
/// `from` to `to` (exclusive), those where `area` changed, and how many of
/// them showed the video in all its tiles that changed; and in how many
/// looks of the whole run a tile of none of `windows` showed the video, as
/// a tile of the taskbar or of the desktop. A tile is an area's if at least
/// half of it lies in it, as a window owns a tile.
pub(super) fn shown(
    report: &Report,
    width: u32,
    area: Area,
    (from, to): (u32, u32),
    windows: &[Area],
) -> (u32, u32, u32) {
    let columns = width.div_ceil(TILE);
    let owns = |a: Area, t: usize| {
        let (x, y) = (t as u32 % columns * TILE, t as u32 / columns * TILE);
        let w = (x + TILE).min(a.2).saturating_sub(x.max(a.0));
        let h = (y + TILE).min(a.3).saturating_sub(y.max(a.1));
        w * h * 2 >= TILE * TILE
    };
    let (mut frames, mut video) = (0, 0);
    // Looks start at frame 1.
    for look in &report.looks[from as usize - 1..to as usize - 1] {
        let changed: Vec<usize> = (0..look.changed.len())
            .filter(|&t| look.changed[t] && owns(area, t))
            .collect();
        if changed.is_empty() {
            continue;
        }
        frames += 1;
        video += u32::from(changed.iter().all(|&t| look.shown[t]));
    }
    let elsewhere = |t: usize| windows.iter().all(|&a| !owns(a, t));
    let beside = report
        .looks
        .iter()
        .filter(|l| l.shown.iter().enumerate().any(|(t, &s)| s && elsewhere(t)))
        .count() as u32;
    (frames, video, beside)
}
