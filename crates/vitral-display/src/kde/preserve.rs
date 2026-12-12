// SPDX-License-Identifier: AGPL-3.0-only
//! The user's own monitors kept as they were when KWin adds one, through
//! `kscreen-doctor`: their scale (e.g. 1.25x), rotation and current mode
//! (resolution and refresh rate) are noted before a virtual monitor is
//! added; only what KWin changed as it appeared is restored, and what the
//! user changes during the session is never undone.

use std::process::Command;

use serde_json::Value;

/// Saved state of one enabled KDE Plasma output before Vitral added a screen.
#[derive(Debug, Clone, PartialEq)]
pub struct OutputState {
    pub name: String,
    pub mode_id: String,
    pub scale: f64,
    pub rotation: u64,
}

/// Snapshot of pre-existing KDE Plasma outputs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub outputs: Vec<OutputState>,
}

/// Reads the current KDE output snapshot using `kscreen-doctor -j`.
pub fn snapshot() -> Option<Snapshot> {
    let out = Command::new("kscreen-doctor").arg("-j").output().ok()?;
    if !out.status.success() {
        return None;
    }
    parse_snapshot(&String::from_utf8_lossy(&out.stdout))
}

/// Checks current KDE outputs against `before` and restores only scale,
/// rotation, or mode/refresh properties that KWin clobbered when the virtual
/// monitor appeared. User layout edits made afterwards are never undone.
pub fn preserve_if_clobbered(before: &Snapshot) {
    let Ok(out) = Command::new("kscreen-doctor").arg("-j").output() else {
        return;
    };
    if !out.status.success() {
        return;
    }
    let Some(now) = parse_snapshot(&String::from_utf8_lossy(&out.stdout)) else {
        return;
    };
    let args = restore_args(before, &now);
    if args.is_empty() {
        return;
    }
    match Command::new("kscreen-doctor").args(&args).output() {
        Ok(res) if res.status.success() => {
            say!("restored KDE Plasma monitor settings ({})", args.join(" "));
        }
        Ok(res) => {
            let err = String::from_utf8_lossy(&res.stderr);
            say!("kscreen-doctor could not restore settings: {err}");
        }
        Err(e) => {
            say!("kscreen-doctor failed: {e}");
        }
    }
}

/// Parses `kscreen-doctor -j` JSON into enabled output snapshots.
pub fn parse_snapshot(json: &str) -> Option<Snapshot> {
    let root: Value = serde_json::from_str(json).ok()?;
    let list = root.get("outputs")?.as_array()?;
    let outputs = list
        .iter()
        .filter(|o| o["enabled"].as_bool() != Some(false))
        .filter_map(|o| {
            let name = o["name"].as_str()?.to_owned();
            let id = o["currentModeId"]
                .as_str()
                .map(str::to_owned)
                .or_else(|| o["currentModeId"].as_u64().map(|n| n.to_string()))?;
            // By its name (1920x1080@60), which stays when KWin numbers the
            // modes again; by its number where it has none.
            let named = o["modes"].as_array().into_iter().flatten().find(|m| {
                m["id"].as_str() == Some(id.as_str())
                    || m["id"].as_u64().map(|n| n.to_string()).as_ref() == Some(&id)
            });
            let mode_id = named
                .and_then(|m| m["name"].as_str())
                .map_or(id, str::to_owned);
            let scale = o["scale"].as_f64().unwrap_or(1.0);
            let rotation = o["rotation"].as_u64().unwrap_or(1);
            Some(OutputState {
                name,
                mode_id,
                scale,
                rotation,
            })
        })
        .collect();
    Some(Snapshot { outputs })
}

/// Computes minimal `kscreen-doctor` arguments to restore any existing output's
/// scale, rotation, or mode/refresh clobbered between `before` and `after`.
pub fn restore_args(before: &Snapshot, after: &Snapshot) -> Vec<String> {
    let mut args = Vec::new();
    for prev in &before.outputs {
        let Some(curr) = after.outputs.iter().find(|o| o.name == prev.name) else {
            continue;
        };
        if curr.mode_id != prev.mode_id {
            args.push(format!("output.{}.mode.{}", prev.name, prev.mode_id));
        }
        if (curr.scale - prev.scale).abs() > 0.005 {
            args.push(format!("output.{}.scale.{}", prev.name, prev.scale));
        }
        if curr.rotation != prev.rotation {
            if let Some(rot) = rotation_name(prev.rotation) {
                args.push(format!("output.{}.rotation.{rot}", prev.name));
            }
        }
    }
    args
}

fn rotation_name(code: u64) -> Option<&'static str> {
    match code {
        1 => Some("normal"),
        2 => Some("left"),
        4 => Some("inverted"),
        8 => Some("right"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_clobbered_scale_rotation_and_refresh_mode_without_touching_positions() {
        let before_json = r#"{
            "outputs": [
                {"name": "eDP-1", "enabled": true, "currentModeId": "42", "scale": 1.25, "rotation": 1},
                {"name": "DP-1", "enabled": true, "currentModeId": "9", "scale": 1.0, "rotation": 2},
                {"name": "HDMI-1", "enabled": false, "currentModeId": "1", "scale": 1.0, "rotation": 1}
            ]
        }"#;
        let after_json = r#"{
            "outputs": [
                {"name": "eDP-1", "enabled": true, "currentModeId": "40", "scale": 1.0, "rotation": 1},
                {"name": "DP-1", "enabled": true, "currentModeId": "9", "scale": 1.0, "rotation": 1},
                {"name": "Virtual-1", "enabled": true, "currentModeId": "1", "scale": 1.0, "rotation": 1}
            ]
        }"#;
        let before = parse_snapshot(before_json).unwrap();
        let after = parse_snapshot(after_json).unwrap();
        assert_eq!(before.outputs.len(), 2);
        assert_eq!(
            restore_args(&before, &after),
            vec![
                "output.eDP-1.mode.42",
                "output.eDP-1.scale.1.25",
                "output.DP-1.rotation.left",
            ]
        );
        // When KWin preserved everything, nothing is changed.
        assert!(restore_args(&before, &before).is_empty());
    }

    #[test]
    fn a_mode_is_known_by_its_name_whatever_its_number() {
        let mode = |id: &str| {
            format!(
                r#"{{"outputs": [{{"name": "eDP-1", "enabled": true, "currentModeId": "{id}",
                "modes": [{{"id": "{id}", "name": "1920x1080@60"}}]}}]}}"#
            )
        };
        let before = parse_snapshot(&mode("1")).unwrap();
        let after = parse_snapshot(&mode("7")).unwrap();
        assert_eq!(before.outputs[0].mode_id, "1920x1080@60");
        assert!(restore_args(&before, &after).is_empty());
    }
}
