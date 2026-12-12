// SPDX-License-Identifier: AGPL-3.0-only
//! Tracks first-frame coverage of an output so the connecting overlay stays up
//! while the sender's initial desktop and taskbar paint into the canvas
//! underneath, then dissolves once 100% of the screen is drawn (or once dark
//! screen updates settle quietly, capped by [`MAX_WAIT_MS`]).

use vitral_proto::{Message, Rect, TILE};

/// Coarse cell size (pixels) used to verify full-screen paint coverage.
const CELL: u32 = 64;

/// Quiet settle window (ms) after the last partial paint when `< 100%` of the
/// coarse grid received updates (for example, a pure-black desktop wallpaper
/// where unchanged black rows are skipped and only windows/taskbar are sent).
pub(crate) const QUIET_SETTLE_MS: f64 = 350.0;

/// Maximum time (ms) to hold the connecting overlay after the first commit
/// before revealing anyway (protects truly all-black monitors and slow links).
pub(crate) const MAX_WAIT_MS: f64 = 2500.0;

/// Tracks initial pixel coverage of one output before revealing the canvas.
#[derive(Debug, Default)]
pub(crate) struct Reveal {
    width: u32,
    height: u32,
    cols: u32,
    rows: u32,
    cells: Vec<bool>,
    covered: usize,
    pending: Vec<Rect>,
    armed_at: Option<f64>,
    last_paint_at: Option<f64>,
    revealed: bool,
    generation: u64,
    quiet_generation: u64,
}

impl Reveal {
    /// Resets for a new session/preamble.
    pub(crate) fn reset(&mut self) {
        self.width = 0;
        self.height = 0;
        self.cols = 0;
        self.rows = 0;
        self.cells.clear();
        self.covered = 0;
        self.pending.clear();
        self.armed_at = None;
        self.last_paint_at = None;
        self.revealed = false;
        self.generation = self.generation.wrapping_add(1);
        self.quiet_generation = self.quiet_generation.wrapping_add(1);
    }

    /// Configures the output dimensions to track before the first reveal.
    pub(crate) fn configure(&mut self, width: u32, height: u32) {
        if self.revealed || width == 0 || height == 0 {
            return;
        }
        if self.width == width && self.height == height && !self.cells.is_empty() {
            return;
        }
        self.width = width;
        self.height = height;
        self.cols = width.div_ceil(CELL);
        self.rows = height.div_ceil(CELL);
        self.cells.clear();
        self.cells.resize((self.cols * self.rows) as usize, false);
        self.covered = 0;
        self.pending.clear();
    }

    /// Queues real pixel regions carried by incoming protocol updates so empty
    /// zero-pixel `OutputConfig` commits never count as painted, and queued
    /// regions only count once `draw()` actually posts them to the page.
    pub(crate) fn note_message(&mut self, msg: &Message) {
        if self.revealed {
            return;
        }
        let rect = match *msg {
            Message::LayerUpdate { rect, .. } | Message::LayerBlend { rect, .. } => rect,
            Message::LayerCopy {
                src, dst_x, dst_y, ..
            } => Rect::new(dst_x, dst_y, src.w, src.h),
            Message::TileDraw { dst_x, dst_y, .. } => Rect::new(dst_x, dst_y, TILE, TILE),
            _ => return,
        };
        if !rect.is_empty() {
            self.pending.push(rect);
        }
    }

    /// Flushes every queued incoming pixel region that was just posted to the
    /// page via `bridge::DRAW`. Returns `Some(quiet_gen)` when armed, at least
    /// one real pixel region was flushed, and coverage is still `< 100%`.
    pub(crate) fn flush_drawn(&mut self, now: f64) -> Option<u64> {
        if self.revealed || self.pending.is_empty() {
            self.pending.clear();
            return None;
        }
        let rects = std::mem::take(&mut self.pending);
        for rect in rects {
            self.cover_rect(rect);
        }
        self.record_paint(now)
    }

    /// Marks `rect` (for example a decoded direct video frame posted to the
    /// page) as drawn now.
    pub(crate) fn mark_rect(&mut self, rect: Rect, now: f64) -> Option<u64> {
        if self.revealed || self.cells.is_empty() || rect.is_empty() {
            return None;
        }
        self.cover_rect(rect);
        self.record_paint(now)
    }

    fn cover_rect(&mut self, rect: Rect) {
        if self.cells.is_empty() || rect.is_empty() {
            return;
        }
        let rx0 = rect.x;
        let ry0 = rect.y;
        let rx1 = rect.x.saturating_add(rect.w);
        let ry1 = rect.y.saturating_add(rect.h);
        let c0 = (rx0 / CELL).min(self.cols);
        let c1 = rx1.div_ceil(CELL).min(self.cols);
        let r0 = (ry0 / CELL).min(self.rows);
        let r1 = ry1.div_ceil(CELL).min(self.rows);
        for row in r0..r1 {
            let py = (row * CELL + CELL / 2).min(self.height - 1);
            if py < ry0 || py >= ry1 {
                continue;
            }
            let base = (row * self.cols) as usize;
            for col in c0..c1 {
                let px = (col * CELL + CELL / 2).min(self.width - 1);
                if px < rx0 || px >= rx1 {
                    continue;
                }
                let cell = &mut self.cells[base + col as usize];
                if !*cell {
                    *cell = true;
                    self.covered += 1;
                }
            }
        }
    }

    fn record_paint(&mut self, now: f64) -> Option<u64> {
        self.last_paint_at = Some(now);
        self.quiet_generation = self.quiet_generation.wrapping_add(1);
        (self.armed_at.is_some() && !self.is_complete()).then_some(self.quiet_generation)
    }

    /// Arms the reveal deadline once the first frame of a new output commits.
    /// Returns `(hard_timer_gen, quiet_timer_gen)` when still incomplete so
    /// the caller can schedule safety and quiet-settle timers.
    pub(crate) fn arm(&mut self, now: f64) -> (Option<u64>, Option<u64>) {
        if self.revealed {
            return (None, None);
        }
        if self.armed_at.is_none() {
            self.armed_at = Some(now);
            if !self.is_complete() {
                let quiet = self.last_paint_at.map(|_| self.quiet_generation);
                return (Some(self.generation), quiet);
            }
        }
        (None, None)
    }

    /// True when every coarse cell of the configured output has been drawn.
    pub(crate) fn is_complete(&self) -> bool {
        !self.cells.is_empty() && self.covered >= self.cells.len()
    }

    /// Returns `true` once when the screen is ready to unveil: 100% painted,
    /// partially painted and quiet for [`QUIET_SETTLE_MS`], or [`MAX_WAIT_MS`]
    /// elapsed since arming.
    pub(crate) fn take_ready(&mut self, now: f64) -> bool {
        if self.revealed {
            return false;
        }
        let Some(since) = self.armed_at else {
            return false;
        };
        let quiet_done = self
            .last_paint_at
            .is_some_and(|last| now - last >= QUIET_SETTLE_MS);
        if self.is_complete() || quiet_done || now - since >= MAX_WAIT_MS {
            self.revealed = true;
            self.cells.clear();
            self.pending.clear();
            return true;
        }
        false
    }

    /// Reveals once partial paints have stopped arriving for [`QUIET_SETTLE_MS`].
    pub(crate) fn quiet_ready(&mut self, quiet_gen: u64) -> bool {
        if self.revealed
            || self.armed_at.is_none()
            || self.last_paint_at.is_none()
            || self.quiet_generation != quiet_gen
        {
            return false;
        }
        self.revealed = true;
        self.cells.clear();
        self.pending.clear();
        true
    }

    /// Forces reveal when the hard safety timer for `generation` expires.
    pub(crate) fn force_ready(&mut self, generation: u64) -> bool {
        if self.revealed || self.generation != generation || self.armed_at.is_none() {
            return false;
        }
        self.revealed = true;
        self.cells.clear();
        self.pending.clear();
        true
    }
}

#[cfg(target_arch = "wasm32")]
impl crate::link::Connection {
    fn schedule_quiet_reveal(&self, quiet_gen: u64) {
        let this = self.this.clone();
        let timeout = wasm_bindgen::closure::Closure::once_into_js(move || {
            crate::video::later(&this, move |c| {
                if c.reveal.quiet_ready(quiet_gen) {
                    c.unveil_screen();
                }
            });
        });
        crate::bridge::set_timeout(
            wasm_bindgen::JsCast::unchecked_ref(&timeout),
            QUIET_SETTLE_MS as i32,
        );
    }

    pub(crate) fn flush_reveal_drawn(&mut self) {
        if let Some(quiet_gen) = self.reveal.flush_drawn(crate::bridge::now()) {
            self.schedule_quiet_reveal(quiet_gen);
        }
    }

    pub(crate) fn note_reveal_paint(&mut self, rect: Rect) {
        if let Some(quiet_gen) = self.reveal.mark_rect(rect, crate::bridge::now()) {
            self.schedule_quiet_reveal(quiet_gen);
        }
    }

    pub(crate) fn arm_reveal(&mut self) {
        let (hard, quiet) = self.reveal.arm(crate::bridge::now());
        if let Some(gen) = hard {
            let this = self.this.clone();
            let timeout = wasm_bindgen::closure::Closure::once_into_js(move || {
                crate::video::later(&this, move |c| {
                    if c.reveal.force_ready(gen) {
                        c.unveil_screen();
                    }
                });
            });
            crate::bridge::set_timeout(
                wasm_bindgen::JsCast::unchecked_ref(&timeout),
                MAX_WAIT_MS as i32,
            );
        }
        if let Some(quiet_gen) = quiet {
            self.schedule_quiet_reveal(quiet_gen);
        }
    }

    pub(crate) fn maybe_reveal(&mut self) {
        if self.reveal.take_ready(crate::bridge::now()) {
            self.unveil_screen();
        }
    }

    pub(crate) fn unveil_screen(&mut self) {
        self.post(
            crate::bridge::SHOW,
            &[crate::status::HIDE.into(), "".into()],
            None,
        );
        self.picture_shown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update(rect: Rect) -> Message {
        Message::LayerUpdate {
            layer: 1,
            rect,
            encoding: vitral_proto::Encoding::Raw,
            data: Vec::new(),
        }
    }

    #[test]
    fn small_single_frame_reveals_immediately_once_drawn() {
        let mut r = Reveal::default();
        r.configure(640, 360);
        r.note_message(&update(Rect::new(0, 0, 640, 360)));
        // Not ready before draw() flushes pixels to the page.
        let _ = r.arm(100.0);
        assert!(!r.take_ready(100.0));
        assert_eq!(r.flush_drawn(100.0), None);
        assert!(r.take_ready(100.0));
        assert!(!r.take_ready(101.0));
    }

    #[test]
    fn paced_bands_hold_reveal_until_last_band_covers_screen() {
        let mut r = Reveal::default();
        r.configure(2340, 1080);
        r.note_message(&update(Rect::new(0, 0, 2340, 200)));
        r.flush_drawn(1000.0);
        let (hard, quiet) = r.arm(1000.0);
        let hard = hard.expect("must arm safety timer");
        let first_quiet = quiet.expect("must arm quiet settle timer");
        assert!(!r.take_ready(1010.0));
        let mut latest_quiet = first_quiet;
        for band in 1..5 {
            let now = 1000.0 + f64::from(band) * 40.0;
            r.note_message(&update(Rect::new(0, band * 200, 2340, 200)));
            latest_quiet = r
                .flush_drawn(now)
                .expect("each partial band refreshes quiet timer");
            assert!(!r.take_ready(now));
        }
        assert!(!r.quiet_ready(first_quiet));
        r.note_message(&update(Rect::new(0, 1000, 2340, 80)));
        assert_eq!(r.flush_drawn(1200.0), None);
        assert!(r.take_ready(1200.0));
        assert!(!r.quiet_ready(latest_quiet));
        assert!(!r.force_ready(hard));
    }

    #[test]
    fn blank_initial_commit_waits_for_real_desktop_before_unveiling() {
        let mut r = Reveal::default();
        r.configure(2340, 1080);
        // Empty 1 KB black commit: draw() runs with zero pending pixel updates.
        assert_eq!(r.flush_drawn(500.0), None);
        let (hard, quiet) = r.arm(500.0);
        let hard = hard.expect("must arm hard timer");
        assert_eq!(quiet, None, "no quiet timer before real pixels arrive");
        assert!(!r.take_ready(1500.0));
        // Real desktop + taskbar arrive 1.2 s later and flush to page.
        r.note_message(&update(Rect::new(0, 0, 2340, 1080)));
        assert_eq!(r.flush_drawn(1700.0), None);
        assert!(r.take_ready(1700.0));
        assert!(!r.force_ready(hard));
    }

    #[test]
    fn dark_desktop_with_taskbar_unveils_after_quiet_settle() {
        let mut r = Reveal::default();
        r.configure(2340, 1080);
        r.note_message(&update(Rect::new(0, 1032, 2340, 48)));
        r.flush_drawn(1000.0);
        let (_hard, quiet) = r.arm(1000.0);
        let q = quiet.expect("must arm quiet settle timer");
        assert!(!r.take_ready(1100.0));
        assert!(r.quiet_ready(q));
        assert!(!r.quiet_ready(q));
    }

    #[test]
    fn safety_timeout_reveals_all_black_screen() {
        let mut r = Reveal::default();
        r.configure(2340, 1080);
        let (hard, _quiet) = r.arm(500.0);
        let hard = hard.expect("must arm");
        assert!(!r.take_ready(2000.0));
        assert!(r.force_ready(hard));
        assert!(!r.force_ready(hard));
    }

    #[test]
    fn reset_invalidates_older_generation_timers() {
        let mut r = Reveal::default();
        r.configure(2340, 1080);
        r.note_message(&update(Rect::new(0, 0, 2340, 200)));
        r.flush_drawn(100.0);
        let (old_hard, old_quiet) = r.arm(100.0);
        let old_hard = old_hard.expect("must arm");
        let old_quiet = old_quiet.expect("must arm quiet");
        r.reset();
        r.configure(2340, 1080);
        let _ = r.arm(200.0);
        assert!(!r.force_ready(old_hard));
        assert!(!r.quiet_ready(old_quiet));
    }
}
