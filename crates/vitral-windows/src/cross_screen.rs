// SPDX-License-Identifier: AGPL-3.0-only
//! Cross-monitor touch dragging without accidental Windows Aero Snap.
//!
//! When a user drags a window titlebar or browser tab with one finger on a
//! touchscreen toward a shared boundary between two monitors, raw clamping at
//! `x = 0` or `x = width - 1` triggers Windows Aero Snap (half-screen split)
//! and traps the window on the current monitor.
//!
//! [`CrossDrag`] keeps a single-finger horizontal drag clear of the 1 px Aero
//! Snap strip on shared monitor edges and, once the finger pushes briefly
//! against that shared edge, glides the injected touch cleanly into the
//! neighboring monitor so windows and tabs cross seamlessly across screens.

use std::time::{Duration, Instant};

use vitral_proto::touch;

use crate::input::Area;

/// Distance from a shared horizontal monitor edge that counts as pushing.
const EDGE_ZONE: i32 = 16;
/// Margin kept inside the monitor while buffering a shared edge push so
/// Windows Aero Snap does not trigger prematurely.
const SNAP_BUFFER: i32 = 4;
/// Sustained push against a shared edge before gliding into the neighbor.
const PUSH_HOLD: Duration = Duration::from_millis(160);
/// Fast horizontal motion step (px) into a shared edge that crosses immediately.
const FAST_PUSH_DX: i32 = 20;
/// Minimum horizontal drag distance before edge crossing or top anti-maximize engages.
const MIN_HORIZ_DRAG: i32 = 28;
/// How far inside the neighboring monitor to land (well past its own Aero Snap edge).
const CROSS_INSET: i32 = 140;
/// Maximum seam tolerance (px) when matching adjacent monitors.
const SEAM_TOLERANCE: i32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

/// Tracks a single-finger drag to support smooth cross-monitor handoff.
#[derive(Default)]
pub struct CrossDrag {
    finger: Option<u32>,
    start: (i32, i32),
    last: (i32, i32),
    edge: Option<(Side, Instant)>,
    crossed: Option<Area>,
}

/// One incoming touch sample on the current monitor.
#[derive(Debug, Clone, Copy)]
pub struct TouchSample {
    pub id: u32,
    pub phase: u8,
    pub active_fingers: usize,
    pub at: (i32, i32),
}

impl CrossDrag {
    /// Maps a local monitor touch sample to a virtual desktop coordinate,
    /// gliding across shared edges when dragging a window/tab.
    pub fn map(
        &mut self,
        sample: TouchSample,
        area: Area,
        monitors: &[Area],
        now: Instant,
    ) -> (i32, i32) {
        let TouchSample {
            id,
            phase,
            active_fingers,
            at: (x, y),
        } = sample;
        let clamped = area.point(x, y);
        // Never intercept multi-touch gestures.
        if active_fingers > 1 {
            self.reset();
            return clamped;
        }
        match phase {
            touch::DOWN => {
                self.finger = Some(id);
                self.start = (x, y);
                self.last = (x, y);
                self.edge = None;
                self.crossed = None;
                clamped
            }
            touch::MOVE if self.finger == Some(id) => {
                let out = self.on_move((x, y), area, monitors, now);
                self.last = (x, y);
                out
            }
            touch::UP | touch::CANCEL if self.finger == Some(id) => {
                let out = if let Some(target) = self.crossed {
                    self.project_onto_neighbor(y, area, target)
                } else {
                    clamped
                };
                self.reset();
                out
            }
            _ => clamped,
        }
    }

    /// True only when `sample` may need the multi-monitor layout for a shared-edge
    /// handoff (a single-finger horizontal drag nearing the left/right bezel or
    /// already crossed), so taps and vertical scrolls never trigger display queries.
    pub fn wants_monitors(&self, sample: TouchSample, area: Area) -> bool {
        if sample.active_fingers > 1 || self.finger != Some(sample.id) {
            return false;
        }
        if self.crossed.is_some() {
            return true;
        }
        if sample.phase != touch::MOVE {
            return false;
        }
        let (x, y) = sample.at;
        let w = i32::try_from(area.width).unwrap_or(i32::MAX);
        let dx = x - self.start.0;
        let dy = y - self.start.1;
        let horiz = dx.abs() >= MIN_HORIZ_DRAG && dx.abs() > dy.abs().saturating_mul(2);
        horiz
            && ((x <= EDGE_ZONE * 2 && dx < 0)
                || (x >= w.saturating_sub(EDGE_ZONE * 2 + 1) && dx > 0))
    }

    pub fn reset(&mut self) {
        self.finger = None;
        self.edge = None;
        self.crossed = None;
    }

    fn on_move(
        &mut self,
        (x, y): (i32, i32),
        area: Area,
        monitors: &[Area],
        now: Instant,
    ) -> (i32, i32) {
        let w = i32::try_from(area.width).unwrap_or(i32::MAX);
        let dx_total = x - self.start.0;
        let dy_total = y - self.start.1;
        let dx_step = x - self.last.0;
        let horiz_drag =
            dx_total.abs() >= MIN_HORIZ_DRAG && dx_total.abs() > dy_total.abs().saturating_mul(2);

        // Once crossed into an adjacent monitor, keep tracking vertically there
        // until the user pulls back well away from the seam.
        if let Some(target) = self.crossed {
            let pulled_back = x > EDGE_ZONE * 3 && x < w.saturating_sub(EDGE_ZONE * 3);
            if !pulled_back {
                return self.project_onto_neighbor(y, area, target);
            }
            self.crossed = None;
            self.edge = None;
        }

        // Prevent accidental Windows Aero-Maximize when sliding a tab/window
        // horizontally along the top strip.
        let safe_y = if horiz_drag && y < 8 { 6 } else { y };

        if !horiz_drag || w <= EDGE_ZONE * 3 {
            self.edge = None;
            return area.point(x, safe_y);
        }

        let pushing = if x <= EDGE_ZONE && dx_total < 0 {
            Some((Side::Left, dx_step <= -FAST_PUSH_DX))
        } else if x >= w.saturating_sub(EDGE_ZONE + 1) && dx_total > 0 {
            Some((Side::Right, dx_step >= FAST_PUSH_DX))
        } else {
            None
        };

        let Some((side, fast)) = pushing else {
            self.edge = None;
            return area.point(x, safe_y);
        };

        let Some(neighbor) = find_neighbor(area, monitors, side, area.y.saturating_add(safe_y))
        else {
            // Outer monitor edge with no adjacent display: leave native Aero Snap intact.
            self.edge = None;
            return area.point(x, safe_y);
        };

        let held_long_enough = match self.edge {
            Some((prev, since)) if prev == side => {
                now.saturating_duration_since(since) >= PUSH_HOLD
            }
            _ => {
                self.edge = Some((side, now));
                false
            }
        };

        if fast || held_long_enough {
            self.crossed = Some(neighbor);
            self.edge = None;
            return self.project_onto_neighbor(safe_y, area, neighbor);
        }

        // Buffer clear of the 1 px Aero Snap trigger while waiting for push confirmation.
        let buffered_x = match side {
            Side::Left => SNAP_BUFFER,
            Side::Right => w.saturating_sub(SNAP_BUFFER + 1).max(0),
        };
        area.point(buffered_x, safe_y)
    }

    fn project_onto_neighbor(&self, local_y: i32, from: Area, target: Area) -> (i32, i32) {
        let tw = i32::try_from(target.width).unwrap_or(i32::MAX);
        let th = i32::try_from(target.height).unwrap_or(i32::MAX);
        let inset = CROSS_INSET.min((tw / 4).max(16));
        let dest_x = if target.x < from.x {
            target.x.saturating_add(tw.saturating_sub(inset).max(0))
        } else {
            target.x.saturating_add(inset)
        };
        let desktop_y = from.y.saturating_add(local_y);
        let dest_y = desktop_y.clamp(
            target.y.saturating_add(8),
            target.y.saturating_add(th.saturating_sub(8).max(8)),
        );
        (dest_x, dest_y)
    }
}

fn find_neighbor(current: Area, monitors: &[Area], side: Side, desktop_y: i32) -> Option<Area> {
    let cur_right = current.x.saturating_add(current.width as i32);
    let cur_bottom = current.y.saturating_add(current.height as i32);
    monitors
        .iter()
        .copied()
        .filter(|&m| m != current)
        .filter(|&m| {
            let m_right = m.x.saturating_add(m.width as i32);
            let m_bottom = m.y.saturating_add(m.height as i32);
            let seam_matches = match side {
                Side::Left => (m_right - current.x).abs() <= SEAM_TOLERANCE,
                Side::Right => (m.x - cur_right).abs() <= SEAM_TOLERANCE,
            };
            let vertical_overlap = m.y < cur_bottom && m_bottom > current.y;
            seam_matches && vertical_overlap
        })
        .min_by_key(|m| {
            let mid = m.y.saturating_add((m.height / 2) as i32);
            (mid - desktop_y).abs()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> (Area, Area, Vec<Area>) {
        let left = Area {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let right = Area {
            x: 1920,
            y: 0,
            width: 2560,
            height: 1600,
        };
        (left, right, vec![left, right])
    }

    fn sample(id: u32, phase: u8, active_fingers: usize, at: (i32, i32)) -> TouchSample {
        TouchSample {
            id,
            phase,
            active_fingers,
            at,
        }
    }

    #[test]
    fn shared_edge_buffers_aero_snap_then_crosses_into_neighbor() {
        let (left, right, monitors) = layout();
        let mut drag = CrossDrag::default();
        let t0 = Instant::now();
        assert_eq!(
            drag.map(sample(1, touch::DOWN, 1, (300, 40)), right, &monitors, t0),
            (2220, 40)
        );
        // Approach the shared edge gently so we test the anti-snap buffer before crossing.
        let _ = drag.map(
            sample(1, touch::MOVE, 1, (20, 40)),
            right,
            &monitors,
            t0 + Duration::from_millis(30),
        );
        // Dragging gently into the shared left edge buffers 4 px inside instead of x = 0.
        let buffered = drag.map(
            sample(1, touch::MOVE, 1, (10, 40)),
            right,
            &monitors,
            t0 + Duration::from_millis(50),
        );
        assert_eq!(buffered, (1924, 40));
        // Holding against the shared edge crosses 140 px into the left monitor.
        let crossed = drag.map(
            sample(1, touch::MOVE, 1, (0, 40)),
            right,
            &monitors,
            t0 + Duration::from_millis(250),
        );
        assert_eq!(crossed, (left.x + left.width as i32 - CROSS_INSET, 40));
        // Releasing finishes cleanly inside the neighbor monitor.
        let up = drag.map(
            sample(1, touch::UP, 1, (0, 40)),
            right,
            &monitors,
            t0 + Duration::from_millis(270),
        );
        assert_eq!(up, crossed);

        // A brisk horizontal push into the shared edge crosses immediately.
        drag.map(sample(2, touch::DOWN, 1, (300, 40)), right, &monitors, t0);
        let fast = drag.map(
            sample(2, touch::MOVE, 1, (2, 40)),
            right,
            &monitors,
            t0 + Duration::from_millis(30),
        );
        assert_eq!(fast, (left.x + left.width as i32 - CROSS_INSET, 40));
    }

    #[test]
    fn outer_edge_without_neighbor_preserves_native_aero_snap() {
        let (_, right, monitors) = layout();
        let mut drag = CrossDrag::default();
        let t0 = Instant::now();
        drag.map(sample(1, touch::DOWN, 1, (2000, 100)), right, &monitors, t0);
        // Right edge of `right` has no neighbor: stays clamped at exact bezel.
        let at = drag.map(
            sample(1, touch::MOVE, 1, (2559, 100)),
            right,
            &monitors,
            t0 + Duration::from_millis(300),
        );
        assert_eq!(at, (1920 + 2559, 100));
    }

    #[test]
    fn horizontal_top_drag_avoids_accidental_aero_maximize() {
        let (_, right, monitors) = layout();
        let mut drag = CrossDrag::default();
        let t0 = Instant::now();
        drag.map(sample(1, touch::DOWN, 1, (500, 12)), right, &monitors, t0);
        let moved = drag.map(
            sample(1, touch::MOVE, 1, (620, 0)),
            right,
            &monitors,
            t0 + Duration::from_millis(40),
        );
        assert_eq!(moved, (1920 + 620, 6));
    }

    #[test]
    fn multi_touch_gestures_are_never_intercepted() {
        let (_, right, monitors) = layout();
        let mut drag = CrossDrag::default();
        let t0 = Instant::now();
        assert_eq!(
            drag.map(sample(1, touch::MOVE, 2, (0, 40)), right, &monitors, t0),
            (1920, 40)
        );
    }

    #[test]
    fn taps_and_vertical_scrolls_never_request_monitor_layout() {
        let (_, right, monitors) = layout();
        let mut drag = CrossDrag::default();
        let t0 = Instant::now();
        let down = sample(1, touch::DOWN, 1, (500, 500));
        assert!(!drag.wants_monitors(down, right));
        drag.map(down, right, &monitors, t0);
        // Vertical scroll never asks for monitor layout.
        let vscroll = sample(1, touch::MOVE, 1, (505, 100));
        assert!(!drag.wants_monitors(vscroll, right));
        // Horizontal drag in middle of screen never asks either.
        let mid = sample(1, touch::MOVE, 1, (300, 500));
        assert!(!drag.wants_monitors(mid, right));
        // Horizontal drag approaching the left edge asks for monitor layout.
        let near_edge = sample(1, touch::MOVE, 1, (12, 500));
        assert!(drag.wants_monitors(near_edge, right));
    }
}
