// SPDX-License-Identifier: AGPL-3.0-only
//! Preserving existing monitors' scale (e.g. 1.25x), rotation, refresh-rate
//! mode, and primary flag when GNOME Mutter attaches a new virtual monitor.
//!
//! Pure planning logic lives here and is unit-tested on every platform; the
//! D-Bus `ApplyMonitorsConfig` call (method 1 = temporary, so user edits made
//! later in GNOME Settings are never overwritten) runs on Linux.

/// Snapshot of one active logical monitor in Mutter's `DisplayConfig`.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedMonitor {
    pub connector: String,
    pub mode_id: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale: f64,
    pub transform: u32,
    pub primary: bool,
}

/// Planned logical monitor entry to submit to `ApplyMonitorsConfig`.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedMonitor {
    pub connector: String,
    pub mode_id: String,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub transform: u32,
    pub primary: bool,
}

/// Compares `before` (all monitors prior to Vitral adding one) against `after`
/// (all monitors once the virtual monitor appeared). Returns `Some(plan)` only
/// when Mutter reset an existing monitor's scale, rotation (`transform`), mode
/// (resolution/Hz), or primary status; returns `None` when existing monitors
/// were left intact.
pub fn plan_restore(
    before: &[SavedMonitor],
    after: &[SavedMonitor],
) -> Option<Vec<PlannedMonitor>> {
    if before.is_empty() || after.is_empty() {
        return None;
    }
    let mut clobbered = false;
    for prev in before {
        let Some(curr) = after.iter().find(|m| m.connector == prev.connector) else {
            continue;
        };
        if (curr.scale - prev.scale).abs() > 0.005
            || curr.transform != prev.transform
            || curr.mode_id != prev.mode_id
            || (prev.primary && !curr.primary)
        {
            clobbered = true;
            break;
        }
    }
    if !clobbered {
        return None;
    }

    let mut plan: Vec<PlannedMonitor> = Vec::with_capacity(after.len());
    let mut right_edge = i32::MIN;
    let mut top_edge = 0i32;
    for prev in before {
        if !after.iter().any(|m| m.connector == prev.connector) {
            continue;
        }
        right_edge = right_edge.max(prev.x.saturating_add(prev.width));
        if prev.primary {
            top_edge = prev.y;
        }
        plan.push(PlannedMonitor {
            connector: prev.connector.clone(),
            mode_id: prev.mode_id.clone(),
            x: prev.x,
            y: prev.y,
            scale: prev.scale,
            transform: prev.transform,
            primary: prev.primary,
        });
    }
    if right_edge == i32::MIN {
        right_edge = 0;
    }
    for added in after
        .iter()
        .filter(|m| !before.iter().any(|p| p.connector == m.connector))
    {
        plan.push(PlannedMonitor {
            connector: added.connector.clone(),
            mode_id: added.mode_id.clone(),
            x: right_edge,
            y: top_edge,
            scale: added.scale,
            transform: added.transform,
            primary: false,
        });
        right_edge = right_edge.saturating_add(added.width);
    }
    Some(plan)
}

/// Picks the scale in `supported` closest to `target` (breaking ties upward so
/// e.g. 150 % on a phone chooses 200 % when GNOME only offers `[1.0, 2.0]`).
pub fn choose_scale(target: f64, supported: &[f64]) -> Option<f64> {
    supported
        .iter()
        .copied()
        .filter(|s| s.is_finite() && *s > 0.0)
        .reduce(|best, s| {
            let db = (best - target).abs();
            let ds = (s - target).abs();
            if ds + 1e-6 < db || ((ds - db).abs() <= 1e-6 && s > best) {
                s
            } else {
                best
            }
        })
}

/// Builds a monitor plan changing only `connector`'s scale to `new_scale`.
///
/// In physical layout (`!logical_layout`), monitor rectangles stay in physical
/// pixels so positions are untouched. In logical layout (`logical_layout`),
/// adjacent monitors shift cleanly to preserve flush edges with no gaps or
/// overlaps, and the bounding box is normalized to start at `(0, 0)`.
pub fn plan_scale(
    current: &[SavedMonitor],
    connector: &str,
    new_scale: f64,
    phys_size: (i32, i32),
    logical_layout: bool,
) -> Option<Vec<PlannedMonitor>> {
    if !new_scale.is_finite() || new_scale <= 0.0 {
        return None;
    }
    let target = current.iter().find(|m| m.connector == connector)?;
    let (mut phys_w, mut phys_h) = phys_size;
    if target.transform % 2 == 1 {
        std::mem::swap(&mut phys_w, &mut phys_h);
    }
    let (new_w, new_h) = if logical_layout {
        (
            (f64::from(phys_w) / new_scale).round() as i32,
            (f64::from(phys_h) / new_scale).round() as i32,
        )
    } else {
        (target.width, target.height)
    };
    let dx = new_w - target.width;
    let dy = new_h - target.height;
    let old_right = target.x.saturating_add(target.width);
    let old_bottom = target.y.saturating_add(target.height);

    let mut plan: Vec<PlannedMonitor> = current
        .iter()
        .map(|m| {
            let mut x = m.x;
            let mut y = m.y;
            let scale = if m.connector == connector {
                new_scale
            } else {
                if logical_layout {
                    if m.x >= old_right {
                        x = x.saturating_add(dx);
                    } else if m.y >= old_bottom
                        && m.x < old_right
                        && m.x.saturating_add(m.width) > target.x
                    {
                        y = y.saturating_add(dy);
                    }
                }
                m.scale
            };
            PlannedMonitor {
                connector: m.connector.clone(),
                mode_id: m.mode_id.clone(),
                x,
                y,
                scale,
                transform: m.transform,
                primary: m.primary,
            }
        })
        .collect();

    if logical_layout {
        let min_x = plan.iter().map(|m| m.x).min().unwrap_or(0);
        let min_y = plan.iter().map(|m| m.y).min().unwrap_or(0);
        if min_x != 0 || min_y != 0 {
            for m in &mut plan {
                m.x -= min_x;
                m.y -= min_y;
            }
        }
    }
    Some(plan)
}

/// Builds a monitor plan that keeps every monitor's mode, scale, transform and
/// coordinates intact while making only `connector` primary.
pub fn plan_primary(current: &[SavedMonitor], connector: &str) -> Option<Vec<PlannedMonitor>> {
    if !current.iter().any(|m| m.connector == connector) {
        return None;
    }
    Some(
        current
            .iter()
            .map(|m| PlannedMonitor {
                connector: m.connector.clone(),
                mode_id: m.mode_id.clone(),
                x: m.x,
                y: m.y,
                scale: m.scale,
                transform: m.transform,
                primary: m.connector == connector,
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(
        connector: &str,
        mode_id: &str,
        x: i32,
        scale: f64,
        transform: u32,
        primary: bool,
    ) -> SavedMonitor {
        SavedMonitor {
            connector: connector.into(),
            mode_id: mode_id.into(),
            x,
            y: 0,
            width: 1920,
            height: 1080,
            scale,
            transform,
            primary,
        }
    }

    #[test]
    fn restores_clobbered_scale_rotation_refresh_and_primary_keeping_virtual_on_right() {
        let before = vec![
            mon("eDP-1", "2560x1600@120.000", 0, 1.25, 0, true),
            mon("DP-1", "1920x1080@144.000", 1920, 1.0, 1, false),
        ];
        // Mutter reset eDP-1 scale 1.25 -> 1.0 and DP-1 refresh 144 -> 60 & rotation 1 -> 0.
        let after = vec![
            mon("Meta-0", "1920x1080@60.000", 0, 1.0, 0, true),
            mon("eDP-1", "2560x1600@60.000", 1920, 1.0, 0, false),
            mon("DP-1", "1920x1080@60.000", 3840, 1.0, 0, false),
        ];
        let plan = plan_restore(&before, &after).expect("clobbered state should trigger restore");
        assert_eq!(plan.len(), 3);
        assert_eq!(plan[0].connector, "eDP-1");
        assert_eq!(plan[0].scale, 1.25);
        assert_eq!(plan[0].mode_id, "2560x1600@120.000");
        assert!(plan[0].primary);
        assert_eq!(plan[1].connector, "DP-1");
        assert_eq!(plan[1].transform, 1);
        assert_eq!(plan[1].mode_id, "1920x1080@144.000");
        assert_eq!(plan[2].connector, "Meta-0");
        assert_eq!(plan[2].x, 3840);
        assert!(!plan[2].primary);
    }

    #[test]
    fn returns_none_when_existing_monitors_were_preserved() {
        let before = vec![mon("eDP-1", "2560x1600@120.000", 0, 1.25, 0, true)];
        let after = vec![
            mon("eDP-1", "2560x1600@120.000", 0, 1.25, 0, true),
            mon("Meta-0", "1920x1080@60.000", 1920, 1.0, 0, false),
        ];
        assert!(plan_restore(&before, &after).is_none());
    }

    #[test]
    fn chooses_exact_or_nearest_supported_scale_breaking_ties_upward() {
        assert_eq!(choose_scale(2.0, &[1.0, 2.0]), Some(2.0));
        assert_eq!(choose_scale(1.5, &[1.0, 2.0]), Some(2.0));
        assert_eq!(choose_scale(1.25, &[1.0, 2.0]), Some(1.0));
        assert_eq!(choose_scale(1.5, &[1.0, 1.25, 1.5, 1.75, 2.0]), Some(1.5));
        assert_eq!(choose_scale(1.75, &[1.0, 1.25, 1.5, 1.75, 2.0]), Some(1.75));
        assert_eq!(choose_scale(2.0, &[]), None);
    }

    #[test]
    fn plans_scale_preserving_adjacency_in_physical_and_logical_layouts() {
        let current = vec![
            mon("eDP-1", "1920x1080@60.052", 0, 1.0, 0, true),
            SavedMonitor {
                width: 2340,
                height: 1080,
                ..mon("Meta-0", "2340x1080@120.000", 1920, 1.0, 0, false)
            },
            mon("Meta-1", "1920x1080@60.000", 4260, 1.0, 0, false),
        ];
        // Physical layout: coordinates untouched, only Meta-0 scale changes.
        let phys = plan_scale(&current, "Meta-0", 2.0, (2340, 1080), false).unwrap();
        assert_eq!(phys[0].x, 0);
        assert_eq!(phys[1].x, 1920);
        assert_eq!(phys[1].scale, 2.0);
        assert_eq!(phys[2].x, 4260);

        // Logical layout: Meta-0 shrinks from 2340 to 1170 -> Meta-1 shifts left to 3090.
        let logi = plan_scale(&current, "Meta-0", 2.0, (2340, 1080), true).unwrap();
        assert_eq!(logi[0].x, 0);
        assert_eq!(logi[1].x, 1920);
        assert_eq!(logi[1].scale, 2.0);
        assert_eq!(logi[2].x, 3090);
    }

    #[test]
    fn plans_primary_monitor_without_changing_layout_or_scales() {
        let current = vec![
            mon("eDP-1", "1920x1080@60.052", 0, 1.0, 0, true),
            mon("Meta-0", "2340x1080@120.000", 1920, 2.0, 0, false),
        ];
        let plan = plan_primary(&current, "Meta-0").unwrap();
        assert!(!plan[0].primary);
        assert!(plan[1].primary);
        assert_eq!(plan[1].scale, 2.0);
        assert_eq!(plan[1].x, 1920);
        assert!(plan_primary(&current, "HDMI-9").is_none());
    }
}
