// SPDX-License-Identifier: AGPL-3.0-only
//! Automatic detection and one-click setup for USB cable links:
//! - USB tethering (RNDIS/NCM/ECM addresses carried in the sender URL's `u=` parameter)
//! - Android USB / Wireless Debugging (`adb`): automatically establishes
//!   `adb -s <serial> reverse tcp:<port> tcp:<port>` so the device reaches the
//!   sender locally at `http://127.0.0.1:<port>` (a Chromium Secure Context)
//!   with zero commands, and offers a one-click button to launch Vitral right
//!   on the phone/tablet.

use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use crate::activation::hide_window;

pub mod phone;
pub use phone::UsbPhone;

/// How often USB / ADB devices are re-checked while sharing.
const POLL_EVERY: Duration = Duration::from_secs(3);

/// State of one Android device reported by `adb devices -l`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdbState {
    Ready,
    Unauthorized,
}

/// One Android device visible to `adb`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdbDevice {
    pub serial: String,
    pub model: String,
    pub state: AdbState,
    pub wireless: bool,
    pub tunneled: bool,
}

/// Snapshot of detected USB cable options.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// USB tethering host addresses (from the sender URL's `u=` parameter).
    pub tether_ips: Vec<String>,
    /// Android devices found via `adb`.
    pub adb: Vec<AdbDevice>,
    /// True if `adb` is installed on this computer.
    pub adb_installed: bool,
    /// True if Vitral can install `adb` in one click (`winget` on Windows).
    pub can_install_adb: bool,
    /// A USB phone seen by the OS when no tethering or ADB link is active yet.
    pub usb_phone: Option<UsbPhone>,
}

/// Outcome of a one-click `adb` launch request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchOutcome {
    Opened(String),
    Failed(String),
}

/// Outcome of a one-click `adb` installation request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallOutcome {
    Installed,
    Failed(String),
}

/// Background poller and launcher for USB / ADB connections.
#[derive(Default)]
pub struct Monitor {
    pending: Option<Receiver<Snapshot>>,
    launch_rx: Option<Receiver<LaunchOutcome>>,
    install_rx: Option<Receiver<InstallOutcome>>,
    pub snapshot: Snapshot,
    pub launching: Option<String>,
    pub last_launch: Option<LaunchOutcome>,
    pub installing_adb: bool,
    pub last_install: Option<InstallOutcome>,
    last_started: Option<Instant>,
    tunneled: HashSet<(String, u16)>,
}

impl Monitor {
    /// Polls completed background probes and starts a new one every [`POLL_EVERY`].
    pub fn update(&mut self, port: u16, address: Option<&str>, wake: impl Fn() + Send + 'static) {
        if let Some(rx) = &self.launch_rx {
            if let Ok(outcome) = rx.try_recv() {
                self.launching = None;
                self.launch_rx = None;
                self.last_launch = Some(outcome);
            }
        }
        if let Some(rx) = &self.install_rx {
            if let Ok(outcome) = rx.try_recv() {
                self.installing_adb = false;
                self.install_rx = None;
                if matches!(outcome, InstallOutcome::Installed) {
                    // Trigger an immediate probe so the newly installed adb picks up the phone.
                    self.last_started = None;
                }
                self.last_install = Some(outcome);
            }
        }
        let tether_ips = address.map(tether_ips_from_url).unwrap_or_default();
        if tether_ips != self.snapshot.tether_ips {
            self.snapshot.tether_ips = tether_ips;
        }
        if let Some(rx) = &self.pending {
            if let Ok(mut snap) = rx.try_recv() {
                snap.tether_ips = self.snapshot.tether_ips.clone();
                for dev in &snap.adb {
                    if dev.tunneled {
                        self.tunneled.insert((dev.serial.clone(), port));
                    }
                }
                self.tunneled
                    .retain(|(s, p)| *p == port && snap.adb.iter().any(|d| d.serial == *s));
                self.snapshot = snap;
                self.pending = None;
            }
        }
        let due = self
            .last_started
            .is_none_or(|at| at.elapsed() >= POLL_EVERY);
        if self.pending.is_some() || !due {
            return;
        }
        let known = self.tunneled.clone();
        let prev = self.snapshot.clone();
        let has_tether = !self.snapshot.tether_ips.is_empty();
        let (tx, rx) = mpsc::channel();
        let spawned = thread::Builder::new()
            .name("usb-adb-check".into())
            .spawn(move || {
                let (adb_installed, adb) = probe_adb(port, &known);
                let usb_phone = if !has_tether && adb.is_empty() {
                    phone::detect_usb_phone()
                } else {
                    None
                };
                let can_install_adb =
                    !adb_installed && usb_phone.is_some() && phone::can_install_adb();
                let snap = Snapshot {
                    tether_ips: prev.tether_ips.clone(),
                    adb,
                    adb_installed,
                    can_install_adb,
                    usb_phone,
                };
                let changed = snap != prev;
                if tx.send(snap).is_ok() && changed {
                    wake();
                }
            });
        if spawned.is_ok() {
            self.pending = Some(rx);
            self.last_started = Some(Instant::now());
        }
    }

    /// Resets session state when sharing stops.
    pub fn reset(&mut self) {
        self.pending = None;
        self.launch_rx = None;
        self.install_rx = None;
        self.launching = None;
        self.last_launch = None;
        self.installing_adb = false;
        self.last_install = None;
        self.last_started = None;
        self.tunneled.clear();
        self.snapshot = Snapshot::default();
    }

    /// Installs Google Platform Tools (`adb`) in the background (Windows `winget`).
    pub fn install_adb(&mut self, wake: impl Fn() + Send + 'static) {
        if self.installing_adb {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.installing_adb = true;
        self.last_install = None;
        let spawned = thread::Builder::new()
            .name("usb-adb-install".into())
            .spawn(move || {
                let outcome = match phone::install_adb() {
                    Ok(()) => InstallOutcome::Installed,
                    Err(err) => InstallOutcome::Failed(err),
                };
                if tx.send(outcome).is_ok() {
                    wake();
                }
            });
        if spawned.is_ok() {
            self.install_rx = Some(rx);
        } else {
            self.installing_adb = false;
        }
    }

    /// Sets up `adb reverse` (if needed) and opens `http://127.0.0.1:<port>` on `serial`.
    pub fn open_on_device(
        &mut self,
        serial: String,
        model: String,
        port: u16,
        wake: impl Fn() + Send + 'static,
    ) {
        if self.launching.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.launching = Some(serial.clone());
        self.last_launch = None;
        let spawned = thread::Builder::new()
            .name("usb-adb-open".into())
            .spawn(move || {
                let outcome = match launch_via_adb(&serial, port) {
                    Ok(()) => LaunchOutcome::Opened(model),
                    Err(err) => LaunchOutcome::Failed(err),
                };
                if tx.send(outcome).is_ok() {
                    wake();
                }
            });
        if spawned.is_ok() {
            self.launch_rx = Some(rx);
        } else {
            self.launching = None;
        }
    }
}

/// Extracts the TCP/UDP port from a Vitral receiver URL or address, falling back to 7421.
pub fn port_from_address(address: Option<&str>) -> u16 {
    let Some(addr) = address else {
        return 7421;
    };
    if let Some((_, frag)) = addr.split_once('#') {
        for pair in frag.split('&') {
            if let Some(a) = pair.strip_prefix("a=") {
                if let Some(port) = a.rsplit_once(':').and_then(|(_, p)| p.parse().ok()) {
                    return port;
                }
            }
        }
    }
    let trimmed = addr
        .strip_prefix("http://")
        .or_else(|| addr.strip_prefix("https://"))
        .unwrap_or(addr);
    let authority = trimmed.split(['/', '?', '#']).next().unwrap_or(trimmed);
    authority
        .rsplit_once(':')
        .and_then(|(_, p)| p.parse().ok())
        .unwrap_or(7421)
}

/// Extracts USB tethering IPs carried in a Vitral page fragment (`&u=ip:port,...`).
pub fn tether_ips_from_url(url: &str) -> Vec<String> {
    let Some((_, frag)) = url.split_once('#') else {
        return Vec::new();
    };
    let mut ips = Vec::new();
    for pair in frag.split('&') {
        let Some(list) = pair.strip_prefix("u=") else {
            continue;
        };
        for item in list.split(',') {
            let ip = item.rsplit_once(':').map_or(item, |(h, _)| h).trim();
            if !ip.is_empty() && !ips.iter().any(|existing| existing == ip) {
                ips.push(ip.to_owned());
            }
        }
    }
    ips
}

/// Locates `adb` on `PATH` or common Android SDK / WinGet installation paths.
pub fn find_adb() -> Option<PathBuf> {
    let mut probe = Command::new("adb");
    probe.arg("version");
    hide_window(&mut probe);
    if probe.output().is_ok_and(|o| o.status.success()) {
        return Some(PathBuf::from("adb"));
    }
    adb_candidates()
        .into_iter()
        .find(|candidate| candidate.is_file())
}

fn adb_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            out.push(local.join(r"Android\Sdk\platform-tools\adb.exe"));
            let winget = local.join(r"Microsoft\WinGet\Packages");
            if let Ok(entries) = std::fs::read_dir(winget) {
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    if name.to_string_lossy().starts_with("Google.PlatformTools") {
                        out.push(entry.path().join(r"platform-tools\adb.exe"));
                    }
                }
            }
        }
        if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
            out.push(home.join(r"scoop\shims\adb.exe"));
        }
        out.push(PathBuf::from(r"C:\platform-tools\adb.exe"));
    }
    #[cfg(not(windows))]
    {
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            out.push(home.join("Android/Sdk/platform-tools/adb"));
        }
        out.push(PathBuf::from("/usr/bin/adb"));
        out.push(PathBuf::from("/usr/local/bin/adb"));
    }
    out
}

/// True if `serial` is a safe Android ADB device identifier (no leading `-`
/// flag injection and only standard USB/TCP serial characters).
pub fn is_valid_adb_serial(serial: &str) -> bool {
    (1..=128).contains(&serial.len())
        && !serial.starts_with('-')
        && serial
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b':' | b'_' | b'-'))
}

/// Parses `adb devices -l` output into structured Android device descriptors.
pub fn parse_adb_devices(output: &str) -> Vec<AdbDevice> {
    let mut found = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("List of devices") || line.starts_with('*') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(serial) = parts.next() else {
            continue;
        };
        if !is_valid_adb_serial(serial) {
            continue;
        }
        let state = match parts.next() {
            Some("device") => AdbState::Ready,
            Some("unauthorized") => AdbState::Unauthorized,
            _ => continue,
        };
        let mut model = None;
        let mut device_codename = None;
        for field in parts {
            if let Some(m) = field.strip_prefix("model:") {
                model = Some(m.replace('_', " "));
            } else if let Some(d) = field.strip_prefix("device:") {
                device_codename = Some(d.replace('_', " "));
            }
        }
        let label = model
            .or(device_codename)
            .unwrap_or_else(|| serial.to_owned());
        found.push(AdbDevice {
            serial: serial.to_owned(),
            model: label,
            state,
            wireless: serial.contains(':'),
            tunneled: false,
        });
    }
    found
}

fn probe_adb(port: u16, already_tunneled: &HashSet<(String, u16)>) -> (bool, Vec<AdbDevice>) {
    let Some(adb) = find_adb() else {
        return (false, Vec::new());
    };
    let mut cmd = Command::new(&adb);
    cmd.args(["devices", "-l"]);
    hide_window(&mut cmd);
    let Ok(out) = cmd.output() else {
        return (true, Vec::new());
    };
    if !out.status.success() {
        return (true, Vec::new());
    }
    let mut devices = parse_adb_devices(&String::from_utf8_lossy(&out.stdout));
    for dev in &mut devices {
        if dev.state != AdbState::Ready {
            continue;
        }
        if already_tunneled.contains(&(dev.serial.clone(), port)) {
            dev.tunneled = true;
        } else {
            dev.tunneled = run_reverse(&adb, &dev.serial, port).is_ok();
        }
    }
    (true, devices)
}

fn run_reverse(adb: &PathBuf, serial: &str, port: u16) -> Result<(), String> {
    if !is_valid_adb_serial(serial) {
        return Err("invalid adb device serial".to_owned());
    }
    let spec = format!("tcp:{port}");
    let mut cmd = Command::new(adb);
    cmd.args(["-s", serial, "reverse", &spec, &spec]);
    hide_window(&mut cmd);
    let out = cmd.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

fn launch_via_adb(serial: &str, port: u16) -> Result<(), String> {
    if !is_valid_adb_serial(serial) {
        return Err("invalid adb device serial".to_owned());
    }
    let adb = find_adb().ok_or_else(|| "adb not found".to_owned())?;
    run_reverse(&adb, serial, port)?;
    let url = format!("http://127.0.0.1:{port}");
    let mut cmd = Command::new(&adb);
    cmd.args([
        "-s",
        serial,
        "shell",
        "am",
        "start",
        "-a",
        "android.intent.action.VIEW",
        "-d",
        &url,
    ]);
    hide_window(&mut cmd);
    let out = cmd.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ready_unauthorized_and_wireless_adb_devices() {
        let out = "\
* daemon not running; starting now at tcp:5037
* daemon started successfully
List of devices attached
R5CT90ABCDE            device usb:1-2 product:dm3q model:SM_S918B device:dm3q transport_id:4
192.168.1.44:37421     device product:nabu model:21051182G device:nabu transport_id:5
ZX1G22                 unauthorized usb:1-3 transport_id:6
OFFLINE1               offline
";
        let devices = parse_adb_devices(out);
        assert_eq!(devices.len(), 3);
        assert_eq!(devices[0].serial, "R5CT90ABCDE");
        assert_eq!(devices[0].model, "SM S918B");
        assert_eq!(devices[0].state, AdbState::Ready);
        assert!(!devices[0].wireless);
        assert_eq!(devices[1].model, "21051182G");
        assert!(devices[1].wireless);
        assert_eq!(devices[2].serial, "ZX1G22");
        assert_eq!(devices[2].state, AdbState::Unauthorized);
    }

    #[test]
    fn extracts_port_and_usb_tether_ips_from_urls() {
        let web = "https://vitral.sh/receiver/#v=0&a=192.168.1.5:7421&h=AAA&u=192.168.42.37:7421,10.55.0.2:7421";
        assert_eq!(port_from_address(Some(web)), 7421);
        assert_eq!(tether_ips_from_url(web), ["192.168.42.37", "10.55.0.2"]);
        assert_eq!(port_from_address(Some("http://192.168.1.5:8080/")), 8080);
        assert_eq!(port_from_address(None), 7421);
    }

    #[test]
    fn rejects_malicious_or_flag_like_adb_serials() {
        assert!(is_valid_adb_serial("R5CT90ABCDE"));
        assert!(is_valid_adb_serial("192.168.1.44:37421"));
        assert!(is_valid_adb_serial("emulator-5554"));
        for bad in ["", "-e", "--help", "abc;rm", "foo/bar", "a\0b"] {
            assert!(!is_valid_adb_serial(bad), "{bad:?}");
        }
        let out = "List of devices attached\n-e device model:Evil\nR5CT90 device model:Good\n";
        let devices = parse_adb_devices(out);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].serial, "R5CT90");
    }
}
