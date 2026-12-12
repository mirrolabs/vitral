// SPDX-License-Identifier: AGPL-3.0-only
//! What this program asks of KDE's display configuration through
//! `kscreen-doctor`: which monitor is the main one, and a monitor's scale.
//! KWin lists the monitors it adds among the others, so they are scaled the
//! same way.

use std::process::Command;

use serde_json::Value;

use super::Result;

/// The main monitor's name: the enabled one first in KDE's order (its
/// lowest `priority` from 1), if `kscreen-doctor` says.
pub fn primary() -> Option<String> {
    let out = Command::new("kscreen-doctor").arg("-j").output().ok()?;
    if !out.status.success() {
        return None;
    }
    primary_of(&String::from_utf8_lossy(&out.stdout))
}

/// The main monitor among the outputs of `kscreen-doctor -j`.
fn primary_of(json: &str) -> Option<String> {
    let root: Value = serde_json::from_str(json).ok()?;
    root["outputs"]
        .as_array()?
        .iter()
        .filter(|o| o["enabled"].as_bool() != Some(false))
        .filter_map(|o| {
            Some((
                o["priority"].as_u64().filter(|p| *p > 0)?,
                o["name"].as_str()?,
            ))
        })
        .min_by_key(|(priority, _)| *priority)
        .map(|(_, name)| name.to_owned())
}

/// Makes the monitor `name` the primary display through `kscreen-doctor`
/// (Plasma 6 `priority.1`, falling back to Plasma 5 `primary`).
pub fn set_primary(name: &str) -> Result<()> {
    let mut last_err = String::new();
    for arg in primary_args(name) {
        let done = Command::new("kscreen-doctor")
            .arg(&arg)
            .output()
            .map_err(|e| format!("kscreen-doctor did not run ({e})"))?;
        if done.status.success() {
            return Ok(());
        }
        last_err = String::from_utf8_lossy(&done.stderr).trim().to_owned();
    }
    Err(format!("kscreen-doctor: {last_err}").into())
}

/// `kscreen-doctor` primary arguments to try in order (Plasma 6, then Plasma 5).
fn primary_args(name: &str) -> [String; 2] {
    [
        format!("output.{name}.priority.1"),
        format!("output.{name}.primary"),
    ]
}

/// Scales the monitor `name` to `percent`.
pub fn scale(name: &str, percent: u32) -> Result<()> {
    let done = Command::new("kscreen-doctor")
        .arg(scale_arg(name, percent))
        .output()
        .map_err(|e| format!("kscreen-doctor did not run ({e})"))?;
    if !done.status.success() {
        let said = String::from_utf8_lossy(&done.stderr);
        return Err(format!("kscreen-doctor: {}", said.trim()).into());
    }
    Ok(())
}

/// `kscreen-doctor`'s argument that scales `name` to `percent`.
fn scale_arg(name: &str, percent: u32) -> String {
    format!("output.{name}.scale.{}", f64::from(percent) / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_main_monitor_is_the_enabled_one_first_in_order() {
        let json = r#"{"outputs": [
            {"name": "DP-1", "enabled": true, "priority": 2},
            {"name": "eDP-1", "enabled": true, "priority": 1},
            {"name": "HDMI-1", "enabled": false, "priority": 0},
            {"name": "Virtual-Vitral-1", "enabled": true, "priority": 3}
        ]}"#;
        assert_eq!(primary_of(json).as_deref(), Some("eDP-1"));
        // kscreen-doctor leaves `enabled` out of some outputs it shows.
        let unsaid = r#"{"outputs": [{"name": "Virtual-Vitral-1", "priority": 1}]}"#;
        assert_eq!(primary_of(unsaid).as_deref(), Some("Virtual-Vitral-1"));
        // KWin's virtual backend orders none.
        let none = r#"{"outputs": [{"name": "Virtual-0", "enabled": true, "priority": 0}]}"#;
        assert_eq!(primary_of(none), None);
        assert_eq!(primary_of("not json"), None);
    }

    #[test]
    fn a_scale_is_given_to_kscreen_doctor_as_a_factor() {
        assert_eq!(
            scale_arg("Virtual-Vitral-1", 150),
            "output.Virtual-Vitral-1.scale.1.5"
        );
        assert_eq!(scale_arg("DP-1", 100), "output.DP-1.scale.1");
        assert_eq!(scale_arg("DP-1", 125), "output.DP-1.scale.1.25");
    }

    #[test]
    fn primary_args_try_plasma6_priority_then_plasma5_primary() {
        assert_eq!(
            primary_args("Virtual-Vitral-1"),
            [
                "output.Virtual-Vitral-1.priority.1",
                "output.Virtual-Vitral-1.primary"
            ]
        );
    }
}
