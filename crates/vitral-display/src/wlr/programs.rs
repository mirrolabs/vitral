// SPDX-License-Identifier: AGPL-3.0-only
//! How far the program under the pointer scrolls for a touchpad's fingers,
//! so that a finger's slide on a device moves its content as far as the
//! finger went.
//!
//! The scrolling of a touchpad's fingers (`axis_source` finger) reaches
//! programs in logical pixels, and each toolkit scrolls a multiple of that,
//! its gain, as a touchpad's scrolling would otherwise feel slow. Measured
//! on Sway (`scripts/touch-drag-test.cjs`, `docs/touch-linux.md`): Chromium
//! and Electron take 10 pixels for a wheel step of 120 and scroll 12 times
//! the distance; GTK 4 multiplies it by 2.5, and its content moves 2.2 to
//! 2.4 times as far (2.35 is taken); GTK 3 takes 10 pixels for a wheel
//! step, which scrolls the view's height to the power 2/3. The distance
//! sent is the finger's divided by the gain, so that the content moves with
//! the finger.
//!
//! Sway and Hyprland say which window is where and which process owns it;
//! the files that process mapped name its toolkit (`/proc/PID/maps`), kept
//! by process ID and start time (`/proc/PID/stat`), since the system gives
//! the ID of a process that ended to a new one ([`Toolkits`]). A
//! window of the X server (Xwayland), a toolkit not named here, or a
//! compositor that does not say (labwc, other wlroots compositors) gets
//! [`OTHER`], the middle of those gains.

use std::collections::HashMap;
use std::fs;

use serde_json::Value;

use super::ipc::{hyprland, sway, Compositor, GET_TREE};
use super::windows::children;

/// The gain for a program whose toolkit is not known: the middle, by
/// ratio, of the gains of Chromium and GTK 4, so that it is at most about
/// 2.2 times off either way.
pub(super) const OTHER: f64 = 5.5;
/// The gains taken for GTK 3, whatever its view's height.
const GTK3: std::ops::RangeInclusive<f64> = 1.0..=20.0;
/// How many processes' toolkits are kept: those of the windows a finger
/// scrolls in turn, read again once forgotten.
const KEPT: usize = 64;

/// The toolkit of a program, as far as its scrolling goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Toolkit {
    /// Chromium, and programs built on it (Electron).
    Chromium,
    Gtk4,
    Gtk3,
    Other,
}

impl Toolkit {
    /// The toolkit of a process, from the paths of the files it mapped
    /// (`/proc/PID/maps`). Chromium first: it may load GTK for its dialogs.
    pub(super) fn of_maps(maps: &str) -> Self {
        let has = |name: &str| maps.lines().any(|l| l.trim_end().ends_with(name));
        let loaded = |name: &str| maps.contains(name);
        if has("/resources.pak") && has("/icudtl.dat") {
            Self::Chromium
        } else if loaded("/libgtk-4.so") {
            Self::Gtk4
        } else if loaded("/libgtk-3.so") {
            Self::Gtk3
        } else {
            Self::Other
        }
    }

    /// How many times the distance of a touchpad's scrolling the content of
    /// a window `height` logical pixels tall moves.
    pub(super) fn gain(self, height: f64) -> f64 {
        match self {
            Self::Chromium => 12.0,
            Self::Gtk4 => 2.35,
            Self::Gtk3 => {
                (height.max(1.0).powf(2.0 / 3.0) / 10.0).clamp(*GTK3.start(), *GTK3.end())
            }
            Self::Other => OTHER,
        }
    }
}

/// A window under a point: its process and its height, in logical pixels;
/// no process for a window of the X server, whose programs get the
/// scrolling through it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Under {
    pub pid: Option<u32>,
    pub height: f64,
}

/// The toolkits of the processes seen, by process ID and start time, in
/// clock ticks since boot: a process ID given again names another process.
#[derive(Debug, Default)]
pub(super) struct Toolkits(HashMap<(u32, u64), Toolkit>);

impl Toolkits {
    /// The toolkit of process `pid`, started at `started`, from `read` where
    /// it is not known yet. Past [`KEPT`] processes, those known are
    /// forgotten.
    pub(super) fn of(&mut self, pid: u32, started: u64, read: impl FnOnce() -> Toolkit) -> Toolkit {
        if let Some(toolkit) = self.0.get(&(pid, started)) {
            return *toolkit;
        }
        if self.0.len() >= KEPT {
            self.0.clear();
        }
        let toolkit = read();
        self.0.insert((pid, started), toolkit);
        toolkit
    }

    /// How many processes' toolkits are known.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.0.len()
    }
}

/// The start time of a process, in clock ticks since boot, from its
/// `/proc/PID/stat`: the 22nd field, counted after the parenthesised
/// command name, which may hold spaces and parentheses itself.
pub(super) fn start_time(stat: &str) -> Option<u64> {
    let (_, after_name) = stat.rsplit_once(')')?;
    // The fields after the name start with the 3rd, the state.
    after_name.split_whitespace().nth(22 - 3)?.parse().ok()
}

/// The programs of a monitor, the toolkit of each process seen, and the
/// gain said last in the log.
pub(super) struct Programs {
    compositor: Compositor,
    output: String,
    toolkits: Toolkits,
    said: Option<(Option<u32>, f64)>,
}

impl Programs {
    pub(super) fn new(compositor: Compositor, output: &str) -> Self {
        Self {
            compositor,
            output: output.to_owned(),
            toolkits: Toolkits::default(),
            said: None,
        }
    }

    /// The gain of the program at `at`, in the monitor's pixels, which is
    /// drawn at `scale`; said in the log when it changes.
    pub(super) fn gain_at(&mut self, at: (u32, u32), scale: f64) -> f64 {
        let (pid, toolkit, gain) = self.find(at, scale);
        if self.said != Some((pid, gain)) {
            self.said = Some((pid, gain));
            let process = pid.map_or("a window of the X server or unknown".into(), |p| {
                format!("process {p}")
            });
            say!("finger scrolling: {process} ({toolkit:?}) scrolls {gain:.2} times as far");
        }
        gain
    }

    /// The process at `at`, its toolkit and its gain.
    fn find(&mut self, at: (u32, u32), scale: f64) -> (Option<u32>, Toolkit, f64) {
        let point = (f64::from(at.0) / scale, f64::from(at.1) / scale);
        let under = match &self.compositor {
            Compositor::Sway(path) => sway(path, GET_TREE, "")
                .ok()
                .and_then(|tree| sway_under(&tree, &self.output, point)),
            Compositor::Hyprland(path) => {
                let clients = hyprland(path, "j/clients").ok();
                let monitors = hyprland(path, "j/monitors").ok();
                clients
                    .zip(monitors)
                    .and_then(|(c, m)| hyprland_under(&c, &m, &self.output, point))
            }
            Compositor::Labwc(_) | Compositor::Wlroots => None,
        };
        let Some(Under {
            pid: Some(pid),
            height,
        }) = under
        else {
            return (None, Toolkit::Other, OTHER);
        };
        let started = fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|stat| start_time(&stat));
        let toolkit = match started {
            Some(started) => self.toolkits.of(pid, started, || {
                fs::read_to_string(format!("/proc/{pid}/maps"))
                    .map(|maps| Toolkit::of_maps(&maps))
                    .unwrap_or(Toolkit::Other)
            }),
            // The process has ended.
            None => Toolkit::Other,
        };
        (Some(pid), toolkit, toolkit.gain(height))
    }
}

/// The window of Sway's `tree` under `point` of the monitor `output`, in
/// logical pixels from its corner: a floating one over the tiled ones.
pub(super) fn sway_under(tree: &Value, output: &str, point: (f64, f64)) -> Option<Under> {
    let monitor = children(tree).into_iter().find(|n| n["name"] == output)?;
    let rect = &monitor["rect"];
    let x = rect["x"].as_f64()? + point.0;
    let y = rect["y"].as_f64()? + point.1;
    let mut stack = vec![(monitor, false)];
    let mut tiled = None;
    while let Some((node, floating)) = stack.pop() {
        let mut leaf = true;
        for (key, floats) in [("nodes", false), ("floating_nodes", true)] {
            for child in node[key].as_array().into_iter().flatten() {
                stack.push((child, floating || floats));
                leaf = false;
            }
        }
        if !leaf || node["visible"] != Value::Bool(true) {
            continue;
        }
        let r = &node["rect"];
        let (Some(left), Some(top), Some(width), Some(height)) = (
            r["x"].as_f64(),
            r["y"].as_f64(),
            r["width"].as_f64(),
            r["height"].as_f64(),
        ) else {
            continue;
        };
        if !(left..left + width).contains(&x) || !(top..top + height).contains(&y) {
            continue;
        }
        let shown = node["window_rect"]["height"].as_f64().unwrap_or(height);
        let x11 = node["shell"] == "xwayland";
        let under = Under {
            pid: node["pid"]
                .as_u64()
                .and_then(|p| u32::try_from(p).ok())
                .filter(|_| !x11),
            height: shown,
        };
        if floating {
            return Some(under);
        }
        tiled = tiled.or(Some(under));
    }
    tiled
}

/// The window of Hyprland's answers to `j/clients` and `j/monitors` under
/// `point` of the monitor `output`, in logical pixels from its corner: a
/// floating one over the tiled ones, the one focused last first.
pub(super) fn hyprland_under(
    clients: &str,
    monitors: &str,
    output: &str,
    point: (f64, f64),
) -> Option<Under> {
    let clients: Value = serde_json::from_str(clients).ok()?;
    let monitors: Value = serde_json::from_str(monitors).ok()?;
    let monitor = monitors.as_array()?.iter().find(|m| m["name"] == output)?;
    let x = monitor["x"].as_f64()? + point.0;
    let y = monitor["y"].as_f64()? + point.1;
    let shown = &monitor["activeWorkspace"]["id"];
    clients
        .as_array()?
        .iter()
        .filter(|c| c["monitor"] == monitor["id"] && &c["workspace"]["id"] == shown)
        .filter(|c| c["mapped"] != Value::Bool(false) && c["hidden"] != Value::Bool(true))
        .filter(|c| {
            let (Some(left), Some(top)) = (c["at"][0].as_f64(), c["at"][1].as_f64()) else {
                return false;
            };
            let (Some(w), Some(h)) = (c["size"][0].as_f64(), c["size"][1].as_f64()) else {
                return false;
            };
            (left..left + w).contains(&x) && (top..top + h).contains(&y)
        })
        .min_by_key(|c| {
            let tiled = c["floating"] != Value::Bool(true);
            (tiled, c["focusHistoryID"].as_i64().unwrap_or(i64::MAX))
        })
        .map(|c| Under {
            pid: c["pid"]
                .as_u64()
                .and_then(|p| u32::try_from(p).ok())
                .filter(|_| c["xwayland"] != Value::Bool(true)),
            height: c["size"][1].as_f64().unwrap_or(0.0),
        })
}

#[cfg(test)]
mod tests;
