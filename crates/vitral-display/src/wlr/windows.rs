// SPDX-License-Identifier: AGPL-3.0-only
//! Where the windows of a monitor are, as Sway or Hyprland lists them: told
//! with each picture, the sender sees which window moved, and the receiver
//! copies it from where it was instead of getting it again
//! ([`vitral_sender::screen::moves`]). These compositors list them through
//! the socket that adds monitors; GNOME, only through Vitral's extension
//! ([`vitral_sender::gnome::windows`]).

use serde_json::Value;
use vitral_sender::screen::WindowRect;

use super::ipc::{hyprland, sway, Compositor, GET_TREE};
use super::Result;

impl Compositor {
    /// The windows shown on the monitor `output`, in its pixels.
    pub fn windows(&self, output: &str) -> Result<Vec<WindowRect>> {
        match self {
            Self::Sway(path) => Ok(sway_windows(&sway(path, GET_TREE, "")?, output)),
            Self::Hyprland(path) => hyprland_windows(
                &hyprland(path, "j/clients")?,
                &hyprland(path, "j/monitors")?,
                output,
            ),
            // No list of where windows are: a window moved is sent again.
            Self::Labwc(_) | Self::Wlroots => Ok(Vec::new()),
        }
    }
}

/// The visible windows of `output` in Sway's tree.
pub(super) fn sway_windows(tree: &Value, output: &str) -> Vec<WindowRect> {
    let mut found = Vec::new();
    let outputs = children(tree);
    let Some(node) = outputs.into_iter().find(|n| n["name"] == output) else {
        return found;
    };
    let origin = (node["rect"]["x"].as_i64(), node["rect"]["y"].as_i64());
    let (Some(ox), Some(oy)) = origin else {
        return found;
    };
    let scale = node["scale"].as_f64().unwrap_or(1.0);
    let mut stack = children(node);
    while let Some(n) = stack.pop() {
        let inner = children(n);
        if inner.is_empty() {
            if n["visible"] == Value::Bool(true) {
                found.extend(sway_window(n, (ox, oy), scale));
            }
        } else {
            stack.extend(inner);
        }
    }
    found
}

/// The tiled and floating nodes inside `node`.
pub(super) fn children(node: &Value) -> Vec<&Value> {
    ["nodes", "floating_nodes"]
        .iter()
        .filter_map(|key| node[*key].as_array())
        .flatten()
        .collect()
}

fn sway_window(node: &Value, origin: (i64, i64), scale: f64) -> Option<WindowRect> {
    let rect = &node["rect"];
    place(
        node["id"].as_u64()?,
        (rect["x"].as_i64()?, rect["y"].as_i64()?),
        (rect["width"].as_i64()?, rect["height"].as_i64()?),
        origin,
        scale,
    )
}

/// A window at `at` of `size` in the desktop's layout, on a monitor at
/// `origin` drawn at `scale`, in that monitor's pixels.
fn place(
    id: u64,
    at: (i64, i64),
    size: (i64, i64),
    origin: (i64, i64),
    scale: f64,
) -> Option<WindowRect> {
    let pixels = |v: i64| (v as f64 * scale).round();
    Some(WindowRect {
        id,
        x: pixels(at.0 - origin.0) as i32,
        y: pixels(at.1 - origin.1) as i32,
        width: u32::try_from(pixels(size.0) as i64).ok()?,
        height: u32::try_from(pixels(size.1) as i64).ok()?,
    })
}

/// The windows of the workspace shown on `output`, from Hyprland's
/// answers to `j/clients` and `j/monitors`.
pub(super) fn hyprland_windows(
    clients: &str,
    monitors: &str,
    output: &str,
) -> Result<Vec<WindowRect>> {
    let clients: Value = serde_json::from_str(clients)?;
    let monitors: Value = serde_json::from_str(monitors)?;
    let monitor = monitors
        .as_array()
        .into_iter()
        .flatten()
        .find(|m| m["name"] == output)
        .ok_or_else(|| format!("Hyprland lists no monitor {output}"))?;
    let origin = (
        monitor["x"].as_i64().unwrap_or(0),
        monitor["y"].as_i64().unwrap_or(0),
    );
    let scale = monitor["scale"].as_f64().unwrap_or(1.0);
    let shown = &monitor["activeWorkspace"]["id"];
    Ok(clients
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["monitor"] == monitor["id"] && &c["workspace"]["id"] == shown)
        .filter(|c| c["mapped"] != Value::Bool(false) && c["hidden"] != Value::Bool(true))
        .filter_map(|c| {
            let address = c["address"].as_str()?.trim_start_matches("0x");
            place(
                u64::from_str_radix(address, 16).ok()?,
                (c["at"][0].as_i64()?, c["at"][1].as_i64()?),
                (c["size"][0].as_i64()?, c["size"][1].as_i64()?),
                origin,
                scale,
            )
        })
        .collect())
}
