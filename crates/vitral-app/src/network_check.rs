// SPDX-License-Identifier: AGPL-3.0-only
//! Whether devices can reach the sender through the system's firewall, looked
//! at when sharing starts, in a thread of its own:
//! - Windows: checks inbound rules for the sender executable and explicit
//!   inbound port-block rules on the listening port, plus whether the active
//!   network profile is marked Public.
//! - Linux: checks active `ufw` or `firewalld` rules for TCP+UDP on the
//!   listening port so the UI can warn and offer a one-click `pkexec` fix.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

/// Linux firewall backend detected as active.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxFirewall {
    Ufw,
    Firewalld,
}

/// What was seen by the firewall check.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Seen {
    /// True if devices can reach the sender and nothing blocks it;
    /// `None` when it could not be told.
    pub allowed: Option<bool>,
    /// The active network is marked public (Windows).
    pub public: bool,
    /// Detected active Linux firewall, when applicable.
    pub linux_firewall: Option<LinuxFirewall>,
}

/// A look at the firewall, and what it saw once it is done.
#[derive(Default)]
pub struct Check {
    pending: Option<Receiver<Seen>>,
    seen: Option<Seen>,
    /// When it started; `None` where nothing was looked at.
    started: Option<Instant>,
}

impl Check {
    /// Starts looking at what the firewall does with `program` on `port`;
    /// `wake` redraws the window when it is seen.
    pub fn start(program: PathBuf, port: u16, wake: impl Fn() + Send + 'static) -> Self {
        let (send, pending) = mpsc::channel();
        let started = thread::Builder::new()
            .name("network check".into())
            .spawn(move || {
                let seen = inspect(&program, port);
                if send.send(seen).is_ok() {
                    wake();
                }
            });
        Self {
            pending: started.is_ok().then_some(pending),
            seen: None,
            started: Some(Instant::now()),
        }
    }

    /// Starts looking again, saying what was seen last until it is done.
    pub fn again(&mut self, program: PathBuf, port: u16, wake: impl Fn() + Send + 'static) {
        let before = self.seen();
        *self = Self::start(program, port, wake);
        self.seen = before;
    }

    /// True once it is done and started more than `age` ago.
    pub fn older_than(&self, age: Duration) -> bool {
        self.pending.is_none() && self.started.is_some_and(|at| at.elapsed() > age)
    }

    /// What was seen, once it is.
    pub fn seen(&mut self) -> Option<Seen> {
        if let Some(seen) = self.pending.as_ref().and_then(|p| p.try_recv().ok()) {
            self.seen = Some(seen);
            self.pending = None;
        }
        self.seen
    }
}

fn inspect(program: &Path, port: u16) -> Seen {
    #[cfg(windows)]
    {
        Seen {
            allowed: allowed_windows(program, port),
            public: crate::activation::network_is_public(),
            linux_firewall: None,
        }
    }
    #[cfg(target_os = "linux")]
    {
        let _ = program;
        inspect_linux(port)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (program, port);
        Seen::default()
    }
}

/// True if an inbound rule of Windows' firewall allows `program` and neither
/// `program` nor `port` is blocked; `None` if PowerShell could not tell.
#[cfg_attr(not(windows), allow(dead_code))]
fn allowed_windows(program: &Path, port: u16) -> Option<bool> {
    let mut command = Command::new(crate::activation::system_powershell());
    command.args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        &windows_script(program, port),
    ]);
    crate::activation::hide_window(&mut command);
    let out = command.output().ok()?;
    match String::from_utf8_lossy(&out.stdout).trim() {
        "allowed" => Some(true),
        "blocked" | "port_blocked" | "none" => Some(false),
        _ => None,
    }
}

/// PowerShell script that says "allowed", "blocked", "port_blocked", or "none"
/// for `program` and listening `port`.
#[cfg_attr(not(windows), allow(dead_code))]
fn windows_script(program: &Path, port: u16) -> String {
    let path = crate::activation::powershell_quoted(&program.to_string_lossy());
    format!(
        "$p = {path}; $port = '{port}'; \
         $r = @(Get-NetFirewallApplicationFilter -ErrorAction SilentlyContinue \
         | Where-Object {{ [Environment]::ExpandEnvironmentVariables($_.Program) -ieq $p }} \
         | Get-NetFirewallRule -ErrorAction SilentlyContinue \
         | Where-Object {{ $_.Enabled -eq 'True' -and $_.Direction -eq 'Inbound' }}); \
         $pb = @(Get-NetFirewallPortFilter -ErrorAction SilentlyContinue \
         | Where-Object {{ $_.LocalPort -eq $port }} \
         | Get-NetFirewallRule -ErrorAction SilentlyContinue \
         | Where-Object {{ $_.Enabled -eq 'True' -and $_.Direction -eq 'Inbound' -and $_.Action -eq 'Block' }}); \
         $public = @(Get-NetConnectionProfile -ErrorAction SilentlyContinue \
         | Where-Object {{ [string]$_.NetworkCategory -eq 'Public' }}).Count -gt 0; \
         $a = @($r | Where-Object {{ $_.Action -eq 'Allow' }}); \
         if ($public) {{ $a = @($a | Where-Object {{ [string]$_.Profile -match 'Public|Any' }}) }}; \
         if ($pb) {{ 'port_blocked' }} \
         elseif ($r | Where-Object {{ $_.Action -eq 'Block' }}) {{ 'blocked' }} \
         elseif ($a) {{ 'allowed' }} \
         else {{ 'none' }}"
    )
}

#[cfg(target_os = "linux")]
fn inspect_linux(port: u16) -> Seen {
    if let Ok(state) = Command::new("firewall-cmd").arg("--state").output() {
        if state.status.success() && String::from_utf8_lossy(&state.stdout).trim() == "running" {
            let ports = Command::new("firewall-cmd")
                .arg("--list-ports")
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
            let allowed = ports.as_deref().map(|p| firewalld_allows(p, port));
            return Seen {
                allowed,
                public: false,
                linux_firewall: Some(LinuxFirewall::Firewalld),
            };
        }
    }
    if let Ok(out) = Command::new("ufw").arg("status").output() {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some(allowed) = parse_ufw_status(&text, port) {
                return Seen {
                    allowed: Some(allowed),
                    public: false,
                    linux_firewall: Some(LinuxFirewall::Ufw),
                };
            }
        }
    }
    if let Ok(conf) = std::fs::read_to_string("/etc/ufw/ufw.conf") {
        if ufw_conf_enabled(&conf) {
            return Seen {
                allowed: None,
                public: false,
                linux_firewall: Some(LinuxFirewall::Ufw),
            };
        }
    }
    Seen {
        allowed: Some(true),
        public: false,
        linux_firewall: None,
    }
}

/// True if `firewall-cmd --list-ports` output allows both TCP and UDP on `port`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn firewalld_allows(list: &str, port: u16) -> bool {
    let tcp = format!("{port}/tcp");
    let udp = format!("{port}/udp");
    let has = |needle: &str| {
        list.split_whitespace()
            .any(|entry| entry == needle || range_contains(entry, port, needle.ends_with("/udp")))
    };
    has(&tcp) && has(&udp)
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn range_contains(entry: &str, port: u16, udp: bool) -> bool {
    let suffix = if udp { "/udp" } else { "/tcp" };
    let Some(range) = entry.strip_suffix(suffix) else {
        return false;
    };
    let Some((lo, hi)) = range.split_once('-') else {
        return false;
    };
    match (lo.parse::<u16>(), hi.parse::<u16>()) {
        (Ok(a), Ok(b)) => a <= port && port <= b,
        _ => false,
    }
}

/// Parses `ufw status` output: `Some(true)` if inactive or allowing TCP+UDP on
/// `port`, `Some(false)` if active without allowing both, `None` if unreadable.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn parse_ufw_status(output: &str, port: u16) -> Option<bool> {
    let lower = output.to_ascii_lowercase();
    if lower.contains("status: inactive") {
        return Some(true);
    }
    if !lower.contains("status: active") {
        return None;
    }
    let p_str = port.to_string();
    let tcp = format!("{port}/tcp");
    let udp = format!("{port}/udp");
    let (mut has_tcp, mut has_udp) = (false, false);
    for line in lower.lines() {
        let mut cols = line.split_whitespace();
        let Some(target) = cols.next() else {
            continue;
        };
        let rest: Vec<&str> = cols.collect();
        let is_allow = rest.first().is_some_and(|w| *w == "allow");
        if !is_allow {
            continue;
        }
        if target == p_str {
            has_tcp = true;
            has_udp = true;
        } else if target == tcp {
            has_tcp = true;
        } else if target == udp {
            has_udp = true;
        }
    }
    Some(has_tcp && has_udp)
}

/// True if `/etc/ufw/ufw.conf` enables UFW (`ENABLED=yes`).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn ufw_conf_enabled(conf: &str) -> bool {
    conf.lines().any(|line| {
        let line = line.trim();
        !line.starts_with('#') && line.eq_ignore_ascii_case("enabled=yes")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_looked_at_again_only_once_done_and_old() {
        let mut check = Check::default();
        assert!(!check.older_than(Duration::ZERO), "nothing looked at");
        let (send, pending) = mpsc::channel();
        check.pending = Some(pending);
        check.started = Some(Instant::now());
        assert!(!check.older_than(Duration::ZERO), "still looking");
        let seen = Seen {
            allowed: Some(true),
            public: false,
            linux_firewall: None,
        };
        send.send(seen).unwrap();
        assert_eq!(check.seen(), Some(seen));
        thread::sleep(Duration::from_millis(5));
        assert!(check.older_than(Duration::ZERO));
        assert!(!check.older_than(Duration::from_secs(60)));
    }

    #[test]
    fn the_program_s_path_stays_one_quoted_word() {
        let script = windows_script(
            Path::new(r"D:\Descargas\it's (20)\vitral-windows.exe"),
            7421,
        );
        assert!(script.contains(r"$p = 'D:\Descargas\it''s (20)\vitral-windows.exe'"));
        assert!(script.contains("$port = '7421'"));
        assert!(script.contains("-ieq $p"), "compared ignoring case");
        assert!(script.contains("'allowed'") && script.contains("'port_blocked'"));
        assert!(script.contains("-match 'Public|Any'"));
    }

    #[test]
    fn linux_firewall_parsers_recognize_ufw_and_firewalld_rules() {
        assert_eq!(parse_ufw_status("Status: inactive\n", 7421), Some(true));
        let active_missing = "Status: active\n\nTo Action From\n22/tcp ALLOW Anywhere\n";
        assert_eq!(parse_ufw_status(active_missing, 7421), Some(false));
        let active_both = "Status: active\n7421/tcp ALLOW Anywhere\n7421/udp ALLOW Anywhere\n";
        assert_eq!(parse_ufw_status(active_both, 7421), Some(true));
        let active_any_proto = "Status: active\n7421 ALLOW Anywhere\n";
        assert_eq!(parse_ufw_status(active_any_proto, 7421), Some(true));
        assert!(ufw_conf_enabled("# comment\nENABLED=yes\n"));
        assert!(!ufw_conf_enabled("ENABLED=no\n"));
        assert!(firewalld_allows("7421/tcp 7421/udp", 7421));
        assert!(firewalld_allows("7400-7450/tcp 7400-7450/udp", 7421));
        assert!(!firewalld_allows("7421/tcp", 7421));
    }
}
