// SPDX-License-Identifier: AGPL-3.0-only
//! The areas of a picture the system says changed (Windows Graphics
//! Capture's dirty regions), and what is read of the picture for them.
//!
//! The area read is their bounds, grown to the tiles of [`ALIGN`] pixels
//! they touch: a change the system says begins at row 25 is read from row
//! 0, so that rows next to what it says, which it may leave out, a title
//! bar or a tab strip drawn with what is below it, are compared too. Only
//! what really changed is recorded and sent; the rows read past it cost a
//! copy off the graphics card, no more.
//!
//! A whole picture read now and then ([`find_missed`]) says in the log
//! where it found a change the system did not say.

use vitral_proto::Rect;

/// The side of the tiles a changed area is read in: the sender's tiles.
pub const ALIGN: u32 = 64;

/// Above this share of the screen, in percent, the areas that changed are
/// read as a whole picture, compared in parallel.
pub const MOST_OF_IT: u64 = 60;

/// An area the system says changed: left, top, width and height, which may
/// reach past the picture.
pub type Region = (i32, i32, i32, i32);

/// What to read of a picture of `size` whose changed areas are `regions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Read {
    /// Nothing changed.
    Nothing,
    /// This area, which holds every area said, grown to tiles.
    Area(Rect),
    /// The whole picture: most of it changed.
    Whole,
}

/// The bounds of `regions` on a picture of `size`, if any is on it.
pub fn bounds(regions: &[Region], (width, height): (u32, u32)) -> Option<Rect> {
    let clip = |v: i32, most: u32| (v.max(0) as u32).min(most);
    let (left, top, right, bottom) = regions
        .iter()
        .map(|&(x, y, w, h)| {
            let (left, top) = (clip(x, width), clip(y, height));
            let right = clip(x.saturating_add(w), width);
            let bottom = clip(y.saturating_add(h), height);
            (left, top, right, bottom)
        })
        .filter(|&(l, t, r, b)| l < r && t < b)
        .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))?;
    Some(Rect::new(left, top, right - left, bottom - top))
}

/// `area` grown to the tiles of [`ALIGN`] pixels it touches, within a
/// picture of `size`.
pub fn aligned(area: Rect, (width, height): (u32, u32)) -> Rect {
    let left = area.x / ALIGN * ALIGN;
    let top = area.y / ALIGN * ALIGN;
    let right = (area.x + area.w).next_multiple_of(ALIGN).min(width);
    let bottom = (area.y + area.h).next_multiple_of(ALIGN).min(height);
    Rect::new(left, top, right - left, bottom - top)
}

/// What to read of a picture of `size` whose changed areas are `regions`.
pub fn to_read(regions: &[Region], size: (u32, u32)) -> Read {
    let Some(area) = bounds(regions, size) else {
        return Read::Nothing;
    };
    let area = aligned(area, size);
    let whole = u64::from(size.0) * u64::from(size.1);
    if area.area() * 100 < whole * MOST_OF_IT {
        Read::Area(area)
    } else {
        Read::Whole
    }
}

/// Where a whole picture found changes outside `said`, the area read for
/// what the system said changed (none if it said nothing): the bounds of
/// the parts of `rows` (for each row, the first and last column that
/// changed) that lie outside it.
pub fn find_missed(rows: &[Option<(u32, u32)>], said: Option<Rect>) -> Option<Rect> {
    let mut found: Option<Rect> = None;
    let mut add = |r: Rect| found = Some(found.map_or(r, |f| f.union(r)));
    for (y, span) in rows.iter().enumerate() {
        let Some((first, last)) = *span else {
            continue;
        };
        let y = y as u32;
        let Some(s) = said.filter(|s| y >= s.y && y < s.y + s.h) else {
            add(Rect::new(first, y, last - first + 1, 1));
            continue;
        };
        if first < s.x {
            add(Rect::new(first, y, last.min(s.x - 1) - first + 1, 1));
        }
        let right = s.x + s.w;
        if last >= right {
            let from = first.max(right);
            add(Rect::new(from, y, last - from + 1, 1));
        }
    }
    found
}

/// Whether the areas said, `regions`, reach the top tiles of a picture of
/// `size`, rows 0 to [`ALIGN`]: what the log says, with them, when asked.
pub fn near_top(regions: &[Region], size: (u32, u32)) -> bool {
    bounds(regions, size).is_some_and(|b| b.y < ALIGN)
}

/// Dirty area accumulated across paced/skipped WGC frames so no change is lost.
#[derive(Default)]
pub struct PendingDirty(Option<Rect>);

impl PendingDirty {
    /// Clears any accumulated dirty bounds.
    pub fn clear(&mut self) {
        self.0 = None;
    }

    /// The area accumulated, if any.
    pub fn area(&self) -> Option<Rect> {
        self.0
    }

    /// Folds skipped-frame `regions` into the pending bounds; returns `false`
    /// when a full-frame read will be required on the next captured frame.
    pub fn fold(&mut self, regions: &[Region], size: (u32, u32)) -> bool {
        match to_read(regions, size) {
            Read::Nothing => true,
            Read::Area(area) => {
                self.0 = Some(self.0.map_or(area, |p| p.union(area)));
                true
            }
            Read::Whole => {
                self.0 = None;
                false
            }
        }
    }

    /// Merges any previously skipped dirty area into the current frame's `read`.
    pub fn merge(&mut self, read: Read, size: (u32, u32)) -> Read {
        let Some(prev) = self.0.take() else {
            return read;
        };
        match read {
            Read::Nothing => Read::Area(prev),
            Read::Area(area) => {
                let merged = prev.union(area);
                if u64::from(merged.w) * u64::from(merged.h) * 2
                    >= u64::from(size.0) * u64::from(size.1)
                {
                    Read::Whole
                } else {
                    Read::Area(merged)
                }
            }
            Read::Whole => Read::Whole,
        }
    }
}

/// The first few of `regions`, for the log.
pub fn said(regions: &[Region]) -> String {
    const FIRST: usize = 8;
    let listed: Vec<String> = regions
        .iter()
        .take(FIRST)
        .map(|(x, y, w, h)| format!("{x},{y} ({w}x{h})"))
        .collect();
    let more = regions.len().saturating_sub(FIRST);
    match (listed.is_empty(), more) {
        (true, _) => "nothing".to_owned(),
        (false, 0) => listed.join(", "),
        (false, more) => format!("{} and {more} more", listed.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tablet's screen.
    const SIZE: (u32, u32) = (2560, 1600);

    #[test]
    fn a_change_said_from_row_25_is_read_from_row_0() {
        // A window's content changes from row 25; the system says so, but
        // the tab strip above it, rows 0 to 24, changed too. Read as said,
        // the area began at row 25 and the strip stayed old.
        let regions = [(300, 25, 900, 600)];
        assert_eq!(bounds(&regions, SIZE), Some(Rect::new(300, 25, 900, 600)));
        let Read::Area(area) = to_read(&regions, SIZE) else {
            panic!("{:?}", to_read(&regions, SIZE));
        };
        assert_eq!(area, Rect::new(256, 0, 960, 640));
        // Every row and column of the strip is read.
        let strip = Rect::new(384, 0, 64, 25);
        assert_eq!(area.union(strip), area);
    }

    #[test]
    fn a_strip_above_the_area_said_is_recorded() {
        use vitral_sender::screen::pixels::{bgra, update_area};
        // A picture whose tab strip, at row 10, and content, at row 100,
        // changed; the system says what changed begins at row 25.
        let (w, h) = (1024u32, 256u32);
        let mut picture = vec![0u8; (w * h * 4) as usize];
        for (x, y) in [(400, 10), (500, 100)] {
            let at = ((y * w + x) * 4) as usize;
            picture[at..at + 3].copy_from_slice(&[255, 255, 255]);
        }
        let regions = [(300, 25, 400, 200)];
        let said = bounds(&regions, (w, h)).expect("an area");
        let Read::Area(read) = to_read(&regions, (w, h)) else {
            panic!("{:?}", to_read(&regions, (w, h)));
        };
        // Read as said, the strip stays old; grown to tiles, it is new.
        for (area, strip_recorded) in [(said, false), (read, true)] {
            let mut screen = vec![0u32; (w * h) as usize];
            let mut rows = Vec::new();
            let from = ((area.y * w + area.x) * 4) as usize;
            let stride = (w * 4) as usize;
            update_area(
                &picture[from..],
                (area, stride),
                w as usize,
                &mut screen,
                &mut rows,
                bgra,
            )
            .expect("read");
            assert_eq!(
                screen[(10 * w + 400) as usize] != 0,
                strip_recorded,
                "{area:?}"
            );
            assert_ne!(screen[(100 * w + 500) as usize], 0);
        }
    }

    #[test]
    fn areas_said_are_read_in_one_area_within_the_picture() {
        // Past the edges, and two apart: their bounds, grown to tiles,
        // clipped to the picture.
        let regions = [(-10, 1590, 20, 40), (2550, 10, 30, 5)];
        assert_eq!(bounds(&regions, SIZE), Some(Rect::new(0, 10, 2560, 1590)));
        assert_eq!(to_read(&regions, SIZE), Read::Whole);
        let regions = [(10, 10, 5, 5), (100, 70, 5, 5)];
        assert_eq!(
            to_read(&regions, SIZE),
            Read::Area(Rect::new(0, 0, 128, 128))
        );
        // A screen whose size is no multiple of the tiles.
        assert_eq!(
            to_read(&[(1070, 2330, 4, 4)], (1080, 2340)),
            Read::Area(Rect::new(1024, 2304, 56, 36))
        );
    }

    #[test]
    fn nothing_said_or_off_the_picture_reads_nothing() {
        assert_eq!(to_read(&[], SIZE), Read::Nothing);
        assert_eq!(to_read(&[(3000, 0, 10, 10)], SIZE), Read::Nothing);
        assert_eq!(to_read(&[(10, 10, 0, 10)], SIZE), Read::Nothing);
    }

    #[test]
    fn most_of_the_screen_is_read_whole() {
        assert_eq!(to_read(&[(0, 0, 2560, 1000)], SIZE), Read::Whole);
        assert_eq!(
            to_read(&[(0, 0, 2560, 800)], SIZE),
            Read::Area(Rect::new(0, 0, 2560, 832))
        );
    }

    #[test]
    fn a_whole_picture_finds_what_the_system_did_not_say() {
        let mut rows = vec![None; 100];
        // Said: rows 25 to 74, columns 300 to 1199; read: grown to tiles.
        let said = Some(aligned(Rect::new(300, 25, 900, 50), SIZE));
        // Changes within what was read are not missed.
        rows[0] = Some((300, 400));
        rows[50] = Some((256, 1215));
        assert_eq!(find_missed(&rows, said), None);
        // Left and right of it, and below it.
        rows[10] = Some((100, 2000));
        rows[90] = Some((5, 6));
        assert_eq!(find_missed(&rows, said), Some(Rect::new(5, 10, 1996, 81)));
        // With nothing said, every change was missed.
        let mut rows = vec![None; 100];
        rows[3] = Some((384, 447));
        assert_eq!(find_missed(&rows, None), Some(Rect::new(384, 3, 64, 1)));
    }

    #[test]
    fn areas_said_near_the_top_are_noted() {
        assert!(near_top(&[(0, 25, 100, 100)], SIZE));
        assert!(near_top(&[(0, 0, 100, 100), (0, 300, 10, 10)], SIZE));
        assert!(!near_top(&[(0, 64, 100, 100)], SIZE));
        assert!(!near_top(&[], SIZE));
        assert_eq!(said(&[]), "nothing");
        assert_eq!(said(&[(0, 25, 100, 10)]), "0,25 (100x10)");
        assert!(said(&[(0, 0, 1, 1); 10]).ends_with("and 2 more"));
    }
}
