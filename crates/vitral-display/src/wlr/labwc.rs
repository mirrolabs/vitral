// SPDX-License-Identifier: AGPL-3.0-only
//! Monitors added to labwc, where its user allows it.
//!
//! labwc has no socket through which a program adds a monitor, but its
//! `VirtualOutputAdd` and `VirtualOutputRemove` actions add and remove a
//! headless output, and its user may bind them to keys in `rc.xml`:
//!
//! ```xml
//! <keybind key="W-A-S-F11"><action name="VirtualOutputAdd" output_name="VITRAL-1" /></keybind>
//! <keybind key="W-A-S-F12"><action name="VirtualOutputRemove" output_name="VITRAL-1" /></keybind>
//! ```
//!
//! Where both are bound, this program presses those keys on a virtual
//! keyboard of its own to add a monitor for a device, then sizes and places
//! it through the output management protocol ([`super::manage`]). One such
//! monitor exists at a time; other devices mirror.

use std::env;
use std::fs;
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};

use super::input::{plain_keymap, XKB_V1};
use super::manage::{configure, Change};
use super::{plain, Result};

/// How long labwc has to add or remove the monitor once its key is pressed.
const WITHIN: Duration = Duration::from_secs(3);

/// The keys bound to labwc's actions, as Linux key codes, with the
/// modifiers held: each modifier's key code and its mask in the keymap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chord {
    pub modifiers: Vec<(u32, u32)>,
    pub key: u32,
}

/// The keys that add and remove a monitor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keys {
    pub add: Chord,
    pub remove: Chord,
}

impl Keys {
    /// The keys labwc's configuration of this session binds to adding and
    /// removing a monitor, if both are bound to keys this program presses.
    pub fn find() -> Option<Self> {
        let pid = env::var("LABWC_PID").ok();
        let given = pid
            .and_then(|pid| fs::read(format!("/proc/{pid}/cmdline")).ok())
            .and_then(|line| config_dir_given(&line));
        let dirs = given.into_iter().chain(config_dirs(
            env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
            env::var_os("HOME").map(PathBuf::from),
        ));
        // labwc reads the first rc.xml it finds.
        let rc = dirs
            .map(|dir| dir.join("rc.xml"))
            .find_map(|path| fs::read_to_string(path).ok())?;
        Some(Self {
            add: chord(&keybind(&rc, "VirtualOutputAdd")?)?,
            remove: chord(&keybind(&rc, "VirtualOutputRemove")?)?,
        })
    }

    /// Adds a monitor of `width` by `height` at `refresh` pictures a second,
    /// right of the others, and returns its name.
    pub fn add(&self, (width, height): (u32, u32), refresh: u32) -> Result<String> {
        let before = plain::outputs()?;
        let right = before.iter().map(|o| o.x + o.width).max().unwrap_or(0);
        press(&self.add)?;
        let started = Instant::now();
        let name = loop {
            let now = plain::outputs()?;
            if let Some(o) = now.iter().find(|o| before.iter().all(|b| b.name != o.name)) {
                break o.name.clone();
            }
            if started.elapsed() > WITHIN {
                return Err("labwc added no monitor when its key was pressed".into());
            }
            thread::sleep(Duration::from_millis(50));
        };
        let change = Change {
            mode: Some((width, height, refresh)),
            at: Some((i32::try_from(right)?, 0)),
            scale: None,
        };
        if let Err(e) = configure(&name, change) {
            let _ = self.remove(&name);
            return Err(e);
        }
        Ok(name)
    }

    /// Removes the monitor `name` this program added.
    pub fn remove(&self, name: &str) -> Result<()> {
        press(&self.remove)?;
        let started = Instant::now();
        while plain::outputs()?.iter().any(|o| o.name == name) {
            if started.elapsed() > WITHIN {
                return Err(format!("labwc kept {name} when its key was pressed").into());
            }
            thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }
}

/// Where labwc looks for its configuration, in its order: the user's, then
/// the system's.
fn config_dirs(config_home: Option<PathBuf>, home: Option<PathBuf>) -> Vec<PathBuf> {
    let user = config_home.or_else(|| home.map(|h| h.join(".config")));
    let system = env::var("XDG_CONFIG_DIRS").unwrap_or_else(|_| "/etc/xdg".into());
    user.into_iter()
        .chain(
            system
                .split(':')
                .filter(|d| !d.is_empty())
                .map(PathBuf::from),
        )
        .map(|dir| dir.join("labwc"))
        .collect()
}

/// The configuration directory given to labwc on its command line
/// (`-C`, `--config-dir`), from `/proc/<pid>/cmdline`.
pub(super) fn config_dir_given(cmdline: &[u8]) -> Option<PathBuf> {
    let args: Vec<String> = cmdline
        .split(|&b| b == 0)
        .map(|a| String::from_utf8_lossy(a).into_owned())
        .collect();
    args.iter().enumerate().find_map(|(i, arg)| {
        if let Some(dir) = arg.strip_prefix("--config-dir=") {
            return Some(PathBuf::from(dir));
        }
        (arg == "-C" || arg == "--config-dir")
            .then(|| args.get(i + 1).map(PathBuf::from))
            .flatten()
    })
}

/// The `key` of the first keybind in `rc` whose actions include `action`.
pub(super) fn keybind(rc: &str, action: &str) -> Option<String> {
    let named = format!("name=\"{}\"", action.to_ascii_lowercase());
    rc.split("<keybind").skip(1).find_map(|bind| {
        let body = bind.split("</keybind>").next()?.replace('\'', "\"");
        if !body.to_ascii_lowercase().contains(&named) {
            return None;
        }
        let key = body.split("key=\"").nth(1)?.split('"').next()?;
        Some(key.to_owned())
    })
}

/// A labwc key, such as `W-A-S-F11`, as this program presses it: Shift,
/// Control, Alt and Super, and a function key.
pub(super) fn chord(text: &str) -> Option<Chord> {
    let mut parts: Vec<&str> = text.split('-').collect();
    let key = function_key(parts.pop()?)?;
    let modifiers = parts
        .into_iter()
        .map(|m| match m {
            "S" => Some((42, 1 << 0)),
            "C" => Some((29, 1 << 2)),
            "A" => Some((56, 1 << 3)),
            "W" => Some((125, 1 << 6)),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Chord { modifiers, key })
}

/// The Linux key code of F1 to F12.
fn function_key(name: &str) -> Option<u32> {
    let n: u32 = name.strip_prefix(['F', 'f'])?.parse().ok()?;
    match n {
        1..=10 => Some(58 + n),
        11 | 12 => Some(76 + n),
        _ => None,
    }
}

#[derive(Default)]
struct Pressing;

/// Presses `chord` on a virtual keyboard of this program's, then lets go.
fn press(chord: &Chord) -> Result<()> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<Pressing>(&connection)?;
    let qh = queue.handle();
    let seat: wl_seat::WlSeat = globals.bind(&qh, 1..=7, ())?;
    let keyboards: ZwpVirtualKeyboardManagerV1 = globals
        .bind(&qh, 1..=1, ())
        .map_err(|_| "labwc takes no virtual keyboard")?;
    let keyboard = keyboards.create_virtual_keyboard(&seat, &qh, ());
    let (keymap, size) = plain_keymap()?;
    keyboard.keymap(XKB_V1, keymap.as_fd(), size);
    // A virtual keyboard says its modifiers itself.
    let mut held = 0;
    let mut time = 0;
    for &(code, mask) in &chord.modifiers {
        keyboard.key(time, code, 1);
        held |= mask;
        keyboard.modifiers(held, 0, 0, 0);
        time += 1;
    }
    keyboard.key(time, chord.key, 1);
    keyboard.key(time + 1, chord.key, 0);
    for &(code, _) in chord.modifiers.iter().rev() {
        keyboard.key(time + 2, code, 0);
    }
    keyboard.modifiers(0, 0, 0, 0);
    queue.roundtrip(&mut Pressing)?;
    keyboard.destroy();
    connection.flush()?;
    Ok(())
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Pressing {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

wayland_client::delegate_noop!(Pressing: ignore wl_seat::WlSeat);
wayland_client::delegate_noop!(Pressing: ignore ZwpVirtualKeyboardManagerV1);
wayland_client::delegate_noop!(Pressing: ignore ZwpVirtualKeyboardV1);
