// SPDX-License-Identifier: AGPL-3.0-only
//! Adding, placing and removing monitors through the compositor's own
//! interface: Sway's IPC socket (`SWAYSOCK`, the i3 IPC message format) or
//! Hyprland's command socket. Neither Wayland protocol of these compositors
//! adds a monitor; both add headless outputs, which the desktop then treats
//! like any connected monitor. labwc has no such interface, but its user
//! may bind its own actions that add one to keys ([`super::labwc`]); other
//! wlroots compositors' monitors are mirrored ([`super::plain`]).

use std::env;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;

use super::{labwc, manage, plain, Result};

/// A compositor of the wlroots family: one this program adds monitors to,
/// or one whose monitors it mirrors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Compositor {
    /// Sway, through the socket at this path.
    Sway(PathBuf),
    /// Hyprland, through the command socket at this path.
    Hyprland(PathBuf),
    /// labwc, the desktop of Raspberry Pi OS, with the keys its user bound
    /// to adding and removing a monitor, if any; mirrored without them.
    Labwc(Option<labwc::Keys>),
    /// Another wlroots compositor that lets programs record its monitors
    /// (screencopy), with no interface this program knows to add one:
    /// mirrored.
    Wlroots,
}

/// A monitor of the desktop, in its layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub name: String,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    pub focused: bool,
}

/// How long a command may take.
const TIMEOUT: Duration = Duration::from_secs(5);
/// Sway's IPC message types used here.
const RUN_COMMAND: u32 = 0;
const GET_OUTPUTS: u32 = 3;
pub(super) const GET_TREE: u32 = 4;
/// The magic string that starts every i3 IPC message.
const MAGIC: &[u8; 6] = b"i3-ipc";

impl Compositor {
    /// The compositor of this session, from its environment, if it is one.
    pub fn detect() -> Option<Self> {
        if let Some(path) = env::var_os("SWAYSOCK") {
            return Some(Self::Sway(path.into()));
        }
        let Some(signature) = env::var_os("HYPRLAND_INSTANCE_SIGNATURE") else {
            let desktop = env::var_os("XDG_CURRENT_DESKTOP");
            if plain::is_labwc(desktop.as_deref(), env::var_os("LABWC_PID").as_deref()) {
                return Some(Self::Labwc(labwc::Keys::find()));
            }
            let wayland = env::var_os("WAYLAND_DISPLAY").is_some();
            return (wayland && plain::records_screens()).then_some(Self::Wlroots);
        };
        let runtime = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
        // Newer Hyprland keeps its sockets under the runtime directory,
        // older under /tmp.
        let candidates: Vec<PathBuf> = runtime
            .into_iter()
            .map(|dir| dir.join("hypr"))
            .chain([PathBuf::from("/tmp/hypr")])
            .map(|dir| dir.join(&signature).join(".socket.sock"))
            .collect();
        let found = candidates.iter().find(|p| p.exists());
        found.or(candidates.first()).cloned().map(Self::Hyprland)
    }

    /// Its name, for messages.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Sway(_) => "Sway",
            Self::Hyprland(_) => "Hyprland",
            Self::Labwc(_) => "labwc",
            Self::Wlroots => "this wlroots compositor",
        }
    }

    /// True if this program can add monitors to it; the others' monitors
    /// are mirrored.
    pub fn adds_monitors(&self) -> bool {
        matches!(
            self,
            Self::Sway(_) | Self::Hyprland(_) | Self::Labwc(Some(_))
        )
    }

    /// True if it takes one added monitor at a time: labwc, whose keys
    /// remove the monitor they added, by its name.
    pub fn adds_one_monitor(&self) -> bool {
        matches!(self, Self::Labwc(_))
    }

    /// Why no monitor is added to it.
    fn no_monitors(&self) -> Box<dyn std::error::Error + Send + Sync> {
        format!("{} adds no monitors for other programs", self.name()).into()
    }

    /// The monitors of the desktop.
    pub fn outputs(&self) -> Result<Vec<Output>> {
        match self {
            Self::Sway(path) => sway_outputs(&sway(path, GET_OUTPUTS, "")?),
            Self::Hyprland(path) => hyprland_outputs(&hyprland(path, "j/monitors")?),
            Self::Labwc(_) | Self::Wlroots => plain::outputs(),
        }
    }

    /// Adds a monitor of `width` by `height` at `refresh` pictures a second,
    /// right of the others, and returns its name.
    pub fn add(&self, (width, height): (u32, u32), refresh: u32) -> Result<String> {
        if !self.adds_monitors() {
            return Err(self.no_monitors());
        }
        let before = self.outputs()?;
        let right = before.iter().map(|o| o.x + o.width).max().unwrap_or(0);
        match self {
            Self::Sway(path) => {
                sway_command(path, "create_output")?;
                let name = self
                    .outputs()?
                    .into_iter()
                    .map(|o| o.name)
                    .find(|name| before.iter().all(|o| &o.name != name))
                    .ok_or("Sway added no output")?;
                let mode =
                    format!("output {name} mode {width}x{height}@{refresh}Hz position {right} 0");
                if let Err(e) = sway_command(path, &mode) {
                    let _ = self.remove(&name);
                    return Err(e);
                }
                Ok(name)
            }
            Self::Hyprland(path) => {
                let name = hyprland_name(&before);
                hyprland_ok(path, &format!("output create headless {name}"))?;
                let rule = format!("keyword monitor {name},{width}x{height}@{refresh},{right}x0,1");
                if let Err(e) = hyprland_ok(path, &rule) {
                    let _ = self.remove(&name);
                    return Err(e);
                }
                Ok(name)
            }
            Self::Labwc(Some(keys)) => keys.add((width, height), refresh),
            Self::Labwc(None) | Self::Wlroots => Err(self.no_monitors()),
        }
    }

    /// Moves the monitor `name` right of the monitor `of`, top aligned: the
    /// monitors of one device's screens side by side.
    pub fn place_right_of(&self, name: &str, of: &str) -> Result<()> {
        let outputs = self.outputs()?;
        let find = |n: &str| outputs.iter().find(|o| o.name == n);
        let (Some(left), Some(o)) = (find(of), find(name)) else {
            return Err(format!("no monitor {of} or {name}").into());
        };
        let (x, y) = (left.x + left.width, left.y);
        if (o.x, o.y) == (x, y) {
            return Ok(());
        }
        match self {
            Self::Sway(path) => sway_command(path, &format!("output {name} position {x} {y}")),
            Self::Hyprland(path) => {
                let rule = format!("keyword monitor {name},{}x{},{x}x{y},1", o.width, o.height);
                hyprland_ok(path, &rule)
            }
            // labwc adds one monitor at a time: no second to place.
            Self::Labwc(_) | Self::Wlroots => Err(self.no_monitors()),
        }
    }

    /// Scales the monitor `name` to `percent`: what is drawn on it, text
    /// first, that many times larger.
    pub fn scale(&self, name: &str, percent: u32) -> Result<()> {
        let factor = f64::from(percent) / 100.0;
        match self {
            Self::Sway(path) => sway_command(path, &format!("output {name} scale {factor}")),
            Self::Hyprland(path) => {
                // A monitor's rule holds its mode and place with its scale.
                let o = self.outputs()?.into_iter().find(|o| o.name == name);
                let o = o.ok_or_else(|| format!("no monitor {name}"))?;
                let rule = format!(
                    "keyword monitor {name},{}x{},{}x{},{factor}",
                    o.width, o.height, o.x, o.y
                );
                hyprland_ok(path, &rule)
            }
            Self::Labwc(Some(_)) => {
                let scale = Some(factor);
                manage::configure(
                    name,
                    manage::Change {
                        scale,
                        ..Default::default()
                    },
                )
            }
            Self::Labwc(None) | Self::Wlroots => Err(self.no_monitors()),
        }
    }

    /// Removes the monitor `name` this program added.
    pub fn remove(&self, name: &str) -> Result<()> {
        match self {
            Self::Sway(path) => sway_command(path, &format!("output {name} unplug")),
            Self::Hyprland(path) => hyprland_ok(path, &format!("output remove {name}")),
            Self::Labwc(Some(keys)) => keys.remove(name),
            Self::Labwc(None) | Self::Wlroots => Err(self.no_monitors()),
        }
    }

    /// The monitor to mirror: `connector` if given, else the focused one.
    pub fn mirrored(&self, connector: Option<&str>) -> Result<String> {
        let outputs = self.outputs()?;
        let found = match connector {
            Some(c) => outputs.iter().find(|o| o.name == c),
            None => outputs.iter().find(|o| o.focused).or(outputs.first()),
        };
        found
            .map(|o| o.name.clone())
            .ok_or_else(|| format!("no monitor {}", connector.unwrap_or("to mirror")).into())
    }
}

fn connect(path: &PathBuf) -> Result<UnixStream> {
    let stream = UnixStream::connect(path)
        .map_err(|e| format!("cannot reach the compositor at {}: {e}", path.display()))?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    Ok(stream)
}

/// One i3 IPC message of `kind` with `payload`.
pub(super) fn sway_message(kind: u32, payload: &str) -> Vec<u8> {
    let mut message = MAGIC.to_vec();
    message.extend_from_slice(&(payload.len() as u32).to_ne_bytes());
    message.extend_from_slice(&kind.to_ne_bytes());
    message.extend_from_slice(payload.as_bytes());
    message
}

/// Sends one message to Sway and returns its answer.
pub(super) fn sway(path: &PathBuf, kind: u32, payload: &str) -> Result<Value> {
    let mut stream = connect(path)?;
    stream.write_all(&sway_message(kind, payload))?;
    let mut header = [0u8; 14];
    stream.read_exact(&mut header)?;
    if &header[..6] != MAGIC {
        return Err("Sway answered in an unknown format".into());
    }
    let length = u32::from_ne_bytes([header[6], header[7], header[8], header[9]]) as usize;
    if length > 16 << 20 {
        return Err("Sway's answer is too long".into());
    }
    let mut body = vec![0u8; length];
    stream.read_exact(&mut body)?;
    Ok(serde_json::from_slice(&body)?)
}

/// Runs one Sway command; an error if Sway refused it.
pub(super) fn sway_command(path: &PathBuf, command: &str) -> Result<()> {
    let answer = sway(path, RUN_COMMAND, command)?;
    let failed = answer
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["success"] != Value::Bool(true));
    match failed {
        Some(r) => Err(format!(
            "Sway refused `{command}`: {}",
            r["error"].as_str().unwrap_or("no reason given")
        )
        .into()),
        None => Ok(()),
    }
}

/// The active outputs in Sway's answer to `get_outputs`.
pub(super) fn sway_outputs(answer: &Value) -> Result<Vec<Output>> {
    let list = answer.as_array().ok_or("Sway listed no outputs")?;
    Ok(list
        .iter()
        .filter(|o| o["active"] != Value::Bool(false))
        .filter_map(|o| {
            let rect = &o["rect"];
            Some(Output {
                name: o["name"].as_str()?.to_owned(),
                x: rect["x"].as_i64()?,
                y: rect["y"].as_i64()?,
                width: rect["width"].as_i64()?,
                height: rect["height"].as_i64()?,
                focused: o["focused"] == Value::Bool(true),
            })
        })
        .collect())
}

/// Sends one command to Hyprland and returns its answer.
pub(super) fn hyprland(path: &PathBuf, command: &str) -> Result<String> {
    let mut stream = connect(path)?;
    stream.write_all(command.as_bytes())?;
    let mut answer = String::new();
    stream.take(16 << 20).read_to_string(&mut answer)?;
    Ok(answer)
}

/// Runs one Hyprland command; an error unless it answered `ok`.
pub(super) fn hyprland_ok(path: &PathBuf, command: &str) -> Result<()> {
    let answer = hyprland(path, command)?;
    if answer.trim() == "ok" {
        Ok(())
    } else {
        Err(format!("Hyprland refused `{command}`: {}", answer.trim()).into())
    }
}

/// The monitors in Hyprland's answer to `j/monitors`.
pub(super) fn hyprland_outputs(answer: &str) -> Result<Vec<Output>> {
    let value: Value = serde_json::from_str(answer)?;
    let list = value.as_array().ok_or("Hyprland listed no monitors")?;
    Ok(list
        .iter()
        .filter_map(|o| {
            Some(Output {
                name: o["name"].as_str()?.to_owned(),
                x: o["x"].as_i64()?,
                y: o["y"].as_i64()?,
                width: o["width"].as_i64()?,
                height: o["height"].as_i64()?,
                focused: o["focused"] == Value::Bool(true),
            })
        })
        .collect())
}

/// A name for a new Hyprland monitor that none of `outputs` has.
pub(super) fn hyprland_name(outputs: &[Output]) -> String {
    (1..)
        .map(|n| format!("VITRAL-{n}"))
        .find(|name| outputs.iter().all(|o| &o.name != name))
        .unwrap_or_else(|| "VITRAL".into())
}
