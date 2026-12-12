// SPDX-License-Identifier: AGPL-3.0-only
//! The windows of Sway and Hyprland, for a device to bring one to its
//! screen or send it to another ([`vitral_sender::bring`]), through the
//! socket that adds monitors. labwc and other wlroots compositors list no
//! windows to other programs: their devices are not offered the list.
//!
//! Sway lists every window in its tree, each output's workspaces under it,
//! the windows put away in its scratchpad under an output of its own
//! (`__i3`), shown here as minimised; each container names its children
//! most recently focused first, which orders the list. Hyprland lists its
//! clients with the order they were focused in; those of a special
//! workspace are shown as minimised. Neither tells where a text field has
//! the keyboard.

use std::collections::HashMap;

use serde_json::Value;
use vitral_sender::bring::{Desktop, Monitor, Window};

use super::ipc::{hyprland, hyprland_ok, sway, sway_command, Compositor, GET_TREE};
use super::Result;

/// Sway's output that holds its scratchpad.
const SCRATCHPAD: &str = "__i3";

/// The windows of Sway or Hyprland.
pub struct Listing(pub Compositor);

impl Listing {
    /// The windows of `compositor`, if it lists them.
    pub fn of(compositor: &Compositor) -> Option<Self> {
        matches!(compositor, Compositor::Sway(_) | Compositor::Hyprland(_))
            .then(|| Self(compositor.clone()))
    }
}

impl Desktop for Listing {
    fn monitors(&self) -> vitral_sender::Result<Vec<Monitor>> {
        Ok(self
            .0
            .outputs()?
            .into_iter()
            .map(|o| Monitor {
                key: o.name.clone(),
                name: o.name,
                // Neither has a main display to speak of.
                primary: false,
            })
            .collect())
    }

    fn windows(&self) -> vitral_sender::Result<Vec<Window>> {
        match &self.0 {
            Compositor::Sway(path) => Ok(sway_listed(&sway(path, GET_TREE, "")?)
                .into_iter()
                .map(|(window, _)| window)
                .collect()),
            Compositor::Hyprland(path) => hyprland_listed(
                &hyprland(path, "j/clients")?,
                &hyprland(path, "j/monitors")?,
            ),
            _ => Err("this compositor lists no windows".into()),
        }
    }

    fn bring(&self, key: u64, monitor: &str) -> vitral_sender::Result<()> {
        let outputs = self.0.outputs()?;
        let Some(output) = outputs.iter().find(|o| o.name == monitor) else {
            return Err(format!("no monitor {monitor}").into());
        };
        match &self.0 {
            Compositor::Sway(path) => {
                let listed = sway_listed(&sway(path, GET_TREE, "")?);
                let (window, floating) = listed
                    .into_iter()
                    .find(|(w, _)| w.key == key)
                    .ok_or("Sway has no such window")?;
                let fit = (output.width, output.height);
                for command in sway_bring(key, &window, floating, fit, monitor) {
                    sway_command(path, &command)?;
                }
                Ok(())
            }
            Compositor::Hyprland(path) => {
                let clients = hyprland(path, "j/clients")?;
                let monitors = hyprland(path, "j/monitors")?;
                for command in hyprland_bring(&clients, &monitors, key, monitor)? {
                    hyprland_ok(path, &command)?;
                }
                Ok(())
            }
            _ => Err("this compositor moves no windows".into()),
        }
    }

    fn can_scale(&self) -> bool {
        // Both scale an output through their socket (`Compositor::scale`).
        true
    }
}

/// The windows in Sway's tree, most recently focused first, each with
/// whether it floats and its size there.
pub(super) fn sway_listed(tree: &Value) -> Vec<(Window, Option<(i64, i64)>)> {
    let mut found = Vec::new();
    for output in focus_order(tree) {
        let Some(name) = output["name"].as_str() else {
            continue;
        };
        let put_away = name == SCRATCHPAD;
        let mut stack = vec![(output, false)];
        while let Some((node, floating)) = stack.pop() {
            let inner = focus_order(node);
            if inner.is_empty() {
                if node["pid"].is_u64() || node["app_id"].is_string() {
                    let size = (
                        node["rect"]["width"].as_i64(),
                        node["rect"]["height"].as_i64(),
                    );
                    let size = floating.then_some(size).and_then(|(w, h)| Some((w?, h?)));
                    found.extend(sway_window(node, name, put_away).map(|w| (w, size)));
                }
                continue;
            }
            // Pushed in reverse, so that the most recent is taken first.
            let floats: Vec<u64> = node["floating_nodes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|n| n["id"].as_u64())
                .collect();
            for child in inner.into_iter().rev() {
                let floating =
                    floating || child["id"].as_u64().is_some_and(|id| floats.contains(&id));
                stack.push((child, floating));
            }
        }
    }
    found
}

/// One window of Sway's tree, on `output`.
fn sway_window(node: &Value, output: &str, put_away: bool) -> Option<Window> {
    let app = node["app_id"]
        .as_str()
        .or_else(|| node["window_properties"]["class"].as_str())
        .unwrap_or_default();
    Some(Window {
        key: node["id"].as_u64()?,
        title: node["name"].as_str().unwrap_or_default().to_owned(),
        app: app.to_owned(),
        monitor: (!put_away).then(|| output.to_owned()),
        minimized: put_away,
        elevated: false,
    })
}

/// The children of a node of Sway's tree, tiled and floating, the most
/// recently focused first, as its `focus` names them.
fn focus_order(node: &Value) -> Vec<&Value> {
    let mut children: Vec<&Value> = ["nodes", "floating_nodes"]
        .iter()
        .filter_map(|key| node[*key].as_array())
        .flatten()
        .collect();
    let focus: Vec<u64> = node["focus"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .collect();
    let rank = |child: &&Value| {
        let id = child["id"].as_u64();
        focus
            .iter()
            .position(|f| Some(*f) == id)
            .unwrap_or(usize::MAX)
    };
    children.sort_by_key(rank);
    children
}

/// The commands that bring Sway's window `key` to `monitor`, of size
/// `fit`: out of the scratchpad first, onto the workspace shown there,
/// focused; a floating window of `floating` size made to fit within the
/// monitor, and centred. Sway places tiled windows itself.
pub(super) fn sway_bring(
    key: u64,
    window: &Window,
    floating: Option<(i64, i64)>,
    fit: (i64, i64),
    monitor: &str,
) -> Vec<String> {
    let mut commands = Vec::new();
    if window.minimized {
        commands.push(format!("[con_id={key}] scratchpad show"));
    }
    commands.push(format!(
        "[con_id={key}] move container to output \"{monitor}\""
    ));
    commands.push(format!("[con_id={key}] focus"));
    if let Some((width, height)) = floating {
        if width > fit.0 || height > fit.1 {
            let (width, height) = (width.min(fit.0), height.min(fit.1));
            commands.push(format!(
                "[con_id={key}] resize set width {width} px height {height} px"
            ));
        }
        commands.push(format!("[con_id={key}] move position center"));
    }
    commands
}

/// The windows of Hyprland's answers to `j/clients` and `j/monitors`, most
/// recently focused first.
pub(super) fn hyprland_listed(clients: &str, monitors: &str) -> vitral_sender::Result<Vec<Window>> {
    let clients: Value = serde_json::from_str(clients)?;
    let monitors: Value = serde_json::from_str(monitors)?;
    let names: HashMap<i64, &str> = monitors
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| Some((m["id"].as_i64()?, m["name"].as_str()?)))
        .collect();
    let mut listed: Vec<(i64, Window)> = clients
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["mapped"] != Value::Bool(false))
        .filter_map(|c| {
            let address = c["address"].as_str()?.trim_start_matches("0x");
            let special = c["workspace"]["name"]
                .as_str()
                .is_some_and(|n| n.starts_with("special"));
            let hidden = special || c["hidden"] == Value::Bool(true);
            let monitor = c["monitor"].as_i64().and_then(|id| names.get(&id));
            let window = Window {
                key: u64::from_str_radix(address, 16).ok()?,
                title: c["title"].as_str().unwrap_or_default().to_owned(),
                app: c["class"].as_str().unwrap_or_default().to_owned(),
                monitor: monitor.filter(|_| !hidden).map(|m| m.to_string()),
                minimized: hidden,
                elevated: false,
            };
            Some((c["focusHistoryID"].as_i64().unwrap_or(i64::MAX), window))
        })
        .collect();
    listed.sort_by_key(|(order, _)| *order);
    Ok(listed.into_iter().map(|(_, w)| w).collect())
}

/// The dispatches that bring Hyprland's window `key` to the workspace shown
/// on `monitor`, focused, and centred if it floats.
pub(super) fn hyprland_bring(
    clients: &str,
    monitors: &str,
    key: u64,
    monitor: &str,
) -> Result<Vec<String>> {
    let clients: Value = serde_json::from_str(clients)?;
    let monitors: Value = serde_json::from_str(monitors)?;
    let client = clients
        .as_array()
        .into_iter()
        .flatten()
        .find(|c| {
            c["address"]
                .as_str()
                .and_then(|a| u64::from_str_radix(a.trim_start_matches("0x"), 16).ok())
                == Some(key)
        })
        .ok_or("Hyprland has no such window")?;
    let workspace = monitors
        .as_array()
        .into_iter()
        .flatten()
        .find(|m| m["name"] == monitor)
        .and_then(|m| m["activeWorkspace"]["id"].as_i64())
        .ok_or_else(|| format!("Hyprland shows no workspace on {monitor}"))?;
    let address = format!("address:0x{key:x}");
    let mut dispatches = vec![
        format!("dispatch movetoworkspacesilent {workspace},{address}"),
        format!("dispatch focuswindow {address}"),
    ];
    if client["floating"] == Value::Bool(true) {
        dispatches.push("dispatch centerwindow".into());
    }
    Ok(dispatches)
}

#[cfg(test)]
mod tests;
