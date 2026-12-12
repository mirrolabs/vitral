// SPDX-License-Identifier: AGPL-3.0-only
//! KDE Plasma's windows, for a device to bring one to its screen or send it
//! to another ([`vitral_sender::bring`]), through a KWin script
//! (`windows.js`) that this program loads with KWin's scripting interface
//! (`org.kde.kwin.Scripting` on the session bus), which asks no permission.
//!
//! The script lists the windows Alt+Tab switches between, the most recently
//! activated first, and the monitors in KDE's order, and calls this
//! program's `Tick` four times a second: with the list where it changed,
//! and the moves it made; the answer is the moves asked for. It moves a
//! window as the user could: shown again if minimised, onto the current
//! virtual desktop and the monitor asked for, within its usable area,
//! centred unless maximised, and activated. KWin does not say where a text
//! field has the keyboard. `Tick` answers only KWin, the current owner of
//! `org.kde.KWin`, and refuses any other caller.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{env, fs};

use serde_json::Value;
use vitral_sender::bring::{Desktop, Monitor, Window};
use zbus::blocking::{connection, Connection, Proxy};

use super::Result;

/// The script, with the names it calls back filled in at load.
const SCRIPT: &str = include_str!("windows.js");
/// The name KWin knows the script by: one is loaded at a time.
const PLUGIN: &str = "vitral-windows";
const PATH: &str = "/com/mirrolabs/Vitral/KWin";
const INTERFACE: &str = "com.mirrolabs.Vitral.KWin";
/// How long the script takes to first call, or to make a move.
const ANSWER_WITHIN: Duration = Duration::from_secs(5);

/// What the script last said, and the moves asked of it.
#[derive(Default)]
struct Shared {
    monitors: Vec<Monitor>,
    windows: Vec<(String, Window)>,
    told: bool,
    asked: Vec<(String, String)>,
    done: HashMap<String, bool>,
}

/// What the script calls.
struct Ticks {
    shared: Arc<Mutex<Shared>>,
    /// The unique bus name of KWin, the owner of `org.kde.KWin`, as last
    /// asked.
    kwin: Mutex<Option<String>>,
}

#[zbus::interface(name = "com.mirrolabs.Vitral.KWin")]
impl Ticks {
    /// The script's report, as JSON; the answer is the moves asked for.
    ///
    /// Returns `AccessDenied` to any caller but KWin.
    async fn tick(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
        report: &str,
    ) -> zbus::fdo::Result<String> {
        let sender = header.sender().map(|s| s.as_str());
        if !self.is_kwin(sender, connection).await {
            return Err(zbus::fdo::Error::AccessDenied(
                "only KWin reports windows to Vitral".into(),
            ));
        }
        Ok(answer(&self.shared, report))
    }
}

impl Ticks {
    /// True if `sender` is KWin's unique bus name. The owner is asked again
    /// where `sender` is not the one known, since KWin may have restarted.
    async fn is_kwin(&self, sender: Option<&str>, connection: &zbus::Connection) -> bool {
        let known = self.kwin.lock().ok().and_then(|k| k.clone());
        if is_owner(sender, known.as_deref()) {
            return true;
        }
        let owner = kwin_owner(connection).await;
        let is_kwin = is_owner(sender, owner.as_deref());
        if let Ok(mut kwin) = self.kwin.lock() {
            *kwin = owner;
        }
        is_kwin
    }
}

/// The unique bus name of the owner of `org.kde.KWin`; `None` where it has
/// none or the bus does not answer.
async fn kwin_owner(connection: &zbus::Connection) -> Option<String> {
    let bus = zbus::fdo::DBusProxy::new(connection).await.ok()?;
    let name = zbus::names::BusName::try_from("org.kde.KWin").ok()?;
    let owner = bus.get_name_owner(name).await.ok()?;
    Some(owner.to_string())
}

/// True if `sender` is the unique bus name `owner`; false where either is
/// unknown.
fn is_owner(sender: Option<&str>, owner: Option<&str>) -> bool {
    matches!((sender, owner), (Some(sender), Some(owner)) if sender == owner)
}

/// Takes in the script's report, as JSON, and gives the moves asked for.
fn answer(shared: &Mutex<Shared>, report: &str) -> String {
    let Ok(mut shared) = shared.lock() else {
        return "[]".into();
    };
    if let Ok(report) = serde_json::from_str::<Value>(report) {
        apply(&mut shared, &report);
    }
    let asked: Vec<[String; 2]> = shared.asked.drain(..).map(|(w, m)| [w, m]).collect();
    serde_json::to_string(&asked).unwrap_or_else(|_| "[]".into())
}

/// Takes in the script's report: the list, where it changed, and the moves
/// it made.
fn apply(shared: &mut Shared, report: &Value) {
    if let Some(state) = report.get("state").filter(|s| s.is_object()) {
        (shared.monitors, shared.windows) = listed(state);
        shared.told = true;
    }
    for done in report["done"].as_array().into_iter().flatten() {
        if let (Some(id), Some(moved)) = (done[0].as_str(), done[1].as_bool()) {
            shared.done.insert(id.to_owned(), moved);
        }
    }
}

/// The monitors and windows of the script's list, the main monitor first.
fn listed(state: &Value) -> (Vec<Monitor>, Vec<(String, Window)>) {
    let monitors = state["monitors"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, m)| {
            let key = m["name"].as_str()?.to_owned();
            let model = m["model"].as_str().unwrap_or_default();
            Some(Monitor {
                name: if model.is_empty() {
                    key.clone()
                } else {
                    model.to_owned()
                },
                key,
                primary: i == 0,
            })
        })
        .collect();
    let windows = state["windows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| {
            let id = w["id"].as_str()?;
            let monitor = w["monitor"].as_str().filter(|m| !m.is_empty());
            let window = Window {
                key: key_of(id),
                title: w["title"].as_str().unwrap_or_default().to_owned(),
                app: w["app"].as_str().unwrap_or_default().to_owned(),
                monitor: monitor.map(str::to_owned),
                minimized: w["minimized"].as_bool().unwrap_or(false),
                elevated: false,
            };
            Some((id.to_owned(), window))
        })
        .collect();
    (monitors, windows)
}

/// The key of the window KWin identifies by `id`, a UUID: its first 64
/// bits.
fn key_of(id: &str) -> u64 {
    let hex: String = id
        .chars()
        .filter(char::is_ascii_hexdigit)
        .take(16)
        .collect();
    u64::from_str_radix(&hex, 16).unwrap_or_default()
}

/// The script with this program's D-Bus name in place.
fn script(service: &str) -> String {
    SCRIPT
        .replace("@SERVICE@", service)
        .replace("@PATH@", PATH)
        .replace("@INTERFACE@", INTERFACE)
}

/// KDE Plasma's windows, through the script.
pub struct Listing {
    shared: Arc<Mutex<Shared>>,
    scripting: Proxy<'static>,
    file: PathBuf,
    _connection: Connection,
}

impl Listing {
    /// Loads the script into KWin, once its first list has come.
    pub fn start() -> Result<Self> {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let connection = connection::Builder::session()?
            .serve_at(
                PATH,
                Ticks {
                    shared: Arc::clone(&shared),
                    kwin: Mutex::new(None),
                },
            )?
            .build()?;
        let service = connection
            .unique_name()
            .ok_or("no name on the session bus")?
            .to_string();
        let dir = env::var_os("XDG_RUNTIME_DIR").ok_or("no XDG_RUNTIME_DIR")?;
        let file =
            PathBuf::from(dir).join(format!("vitral-kwin-windows-{}.js", std::process::id()));
        fs::write(&file, script(&service))?;
        let scripting = Proxy::new(
            &connection,
            "org.kde.KWin",
            "/Scripting",
            "org.kde.kwin.Scripting",
        )?;
        // One left by a program that ended without unloading it.
        let _: zbus::Result<bool> = scripting.call("unloadScript", &(PLUGIN,));
        let path = file.to_string_lossy().into_owned();
        let id: i32 = scripting.call("loadScript", &(path.as_str(), PLUGIN))?;
        if id < 0 {
            return Err("KWin did not load the window script".into());
        }
        let script = Proxy::new(
            &connection,
            "org.kde.KWin",
            format!("/Scripting/Script{id}"),
            "org.kde.kwin.Script",
        )?;
        script.call::<_, _, ()>("run", &())?;
        let listing = Self {
            shared,
            scripting,
            file,
            _connection: connection,
        };
        listing.wait(|s| s.told.then_some(()))?;
        Ok(listing)
    }

    /// Waits for `found` to find what the script said.
    fn wait<T>(&self, found: impl Fn(&mut Shared) -> Option<T>) -> Result<T> {
        let started = Instant::now();
        while started.elapsed() < ANSWER_WITHIN {
            if let Some(found) = self.shared.lock().ok().as_deref_mut().and_then(&found) {
                return Ok(found);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Err("KWin's window script did not answer".into())
    }
}

impl Drop for Listing {
    fn drop(&mut self) {
        let _: zbus::Result<bool> = self.scripting.call("unloadScript", &(PLUGIN,));
        let _ = fs::remove_file(&self.file);
    }
}

impl Desktop for Listing {
    fn monitors(&self) -> vitral_sender::Result<Vec<Monitor>> {
        let shared = self.shared.lock().map_err(|_| "the window list broke")?;
        Ok(shared.monitors.clone())
    }

    fn windows(&self) -> vitral_sender::Result<Vec<Window>> {
        let shared = self.shared.lock().map_err(|_| "the window list broke")?;
        Ok(shared.windows.iter().map(|(_, w)| w.clone()).collect())
    }

    fn bring(&self, key: u64, monitor: &str) -> vitral_sender::Result<()> {
        let id = {
            let mut shared = self.shared.lock().map_err(|_| "the window list broke")?;
            let id = shared
                .windows
                .iter()
                .find(|(_, w)| w.key == key)
                .map(|(id, _)| id.clone())
                .ok_or("KWin has no such window")?;
            shared.done.remove(&id);
            shared.asked.push((id.clone(), monitor.to_owned()));
            id
        };
        match self.wait(|s| s.done.remove(&id))? {
            true => Ok(()),
            false => Err(format!("KWin has no such window, or no monitor {monitor}").into()),
        }
    }

    fn can_scale(&self) -> bool {
        // Through kscreen-doctor (`super::scale`).
        true
    }

    fn can_make_primary(&self) -> bool {
        // Through kscreen-doctor (`super::set_primary`).
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scripts_list_is_taken_in_and_moves_are_answered() {
        let mut shared = Shared::default();
        let report: Value = serde_json::from_str(
            r#"{"state": {
                "monitors": [{"name": "eDP-1", "model": "Panel"},
                             {"name": "Virtual-Vitral-1", "model": ""}],
                "windows": [
                    {"id": "{0b1c2d3e-4f50-6172-8394-a5b6c7d8e9f0}", "title": "Notes",
                     "app": "org.kde.kate", "monitor": "eDP-1", "minimized": false},
                    {"id": "{ffffffff-0000-0000-0000-000000000001}", "title": "Mail",
                     "app": "", "monitor": "", "minimized": true},
                    {"title": "no id"}
                ]},
                "done": [["{0b1c2d3e-4f50-6172-8394-a5b6c7d8e9f0}", true], ["x"]]}"#,
        )
        .unwrap();
        apply(&mut shared, &report);
        assert!(shared.told);
        let names: Vec<_> = shared.monitors.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["Panel", "Virtual-Vitral-1"]);
        assert!(shared.monitors[0].primary && !shared.monitors[1].primary);
        assert_eq!(shared.windows.len(), 2);
        let (_, notes) = &shared.windows[0];
        assert_eq!(notes.key, 0x0b1c_2d3e_4f50_6172);
        assert_eq!(notes.monitor.as_deref(), Some("eDP-1"));
        let (_, mail) = &shared.windows[1];
        assert!(mail.minimized && mail.monitor.is_none());
        assert_eq!(
            shared.done.get("{0b1c2d3e-4f50-6172-8394-a5b6c7d8e9f0}"),
            Some(&true)
        );
        // A report without a list keeps the one known.
        apply(
            &mut shared,
            &serde_json::from_str(r#"{"state": null}"#).unwrap(),
        );
        assert_eq!(shared.windows.len(), 2);
    }

    #[test]
    fn only_the_owner_of_kwins_name_may_report() {
        assert!(is_owner(Some(":1.7"), Some(":1.7")));
        assert!(!is_owner(Some(":1.8"), Some(":1.7")));
        // KWin's name has no owner, or the message no sender.
        assert!(!is_owner(Some(":1.8"), None));
        assert!(!is_owner(None, Some(":1.7")));
        assert!(!is_owner(None, None));
    }

    #[test]
    fn a_report_is_answered_with_the_moves_asked() {
        let shared = Mutex::new(Shared::default());
        let asked = ("{0b1c}".to_owned(), "Virtual-Vitral-1".to_owned());
        shared.lock().unwrap().asked.push(asked);
        let said = answer(&shared, r#"{"state": {"monitors": [], "windows": []}}"#);
        assert_eq!(said, r#"[["{0b1c}","Virtual-Vitral-1"]]"#);
        assert!(shared.lock().unwrap().told);
        // Asked once; a report that is not JSON changes nothing.
        assert_eq!(answer(&shared, "not json"), "[]");
    }

    #[test]
    fn the_script_calls_this_program_back() {
        let text = script(":1.42");
        assert!(text.contains(r#"const SERVICE = ":1.42";"#));
        assert!(text.contains(r#"const PATH = "/com/mirrolabs/Vitral/KWin";"#));
        assert!(!text.contains('@'));
        assert!(text.starts_with("// SPDX-License-Identifier: AGPL-3.0-only"));
    }
}
