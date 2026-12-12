// SPDX-License-Identifier: AGPL-3.0-only
//! What needs an administrator on Windows, so Windows asks the user once,
//! run in a thread of its own: activating the extra screens, which installs
//! the virtual display driver that comes with Vitral (`vitral-windows
//! --install-driver`) and lets devices through the firewall, after which the
//! driver is asked until it answers, as it takes a few seconds to start;
//! letting devices through the firewall alone (`--allow-network`); or
//! removing all of that from the computer (`--uninstall`).

use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use crate::network_check::LinuxFirewall;

/// How an activation ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The driver answers: extending works.
    Ready,
    /// Installed; Windows asks to restart first.
    Restart,
    /// Refused, cancelled, or the driver did not answer.
    Failed,
}

/// What to do as an administrator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    /// Activate the extra screens (and let devices through the firewall).
    ExtraScreens,
    /// Let devices through Windows' firewall.
    Network,
    /// Let devices through an active Linux firewall (`ufw` or `firewalld`).
    LinuxFirewall(LinuxFirewall, u16),
    /// Remove what Vitral installed on Windows: the driver, its
    /// certificate, the firewall's rules.
    Uninstall,
}

/// An activation under way.
pub struct Activation {
    done: Receiver<Outcome>,
}

impl Activation {
    /// Starts `job` with `program`; `wake` redraws the window when it ends.
    pub fn start(program: PathBuf, job: Job, wake: impl Fn() + Send + 'static) -> Self {
        let (tell, done) = mpsc::channel();
        let _ = thread::Builder::new()
            .name("activation".into())
            .spawn(move || {
                let outcome = match job {
                    Job::ExtraScreens => run(&program),
                    Job::Network => match elevated(&program, "--allow-network", None) {
                        Some(_) => Outcome::Ready,
                        None => Outcome::Failed,
                    },
                    Job::Uninstall => {
                        match elevated(&program, "--uninstall", Some(REMOVAL_LIMIT)) {
                            Some(false) => Outcome::Ready,
                            Some(true) => Outcome::Restart,
                            None => Outcome::Failed,
                        }
                    }
                    Job::LinuxFirewall(kind, port) => {
                        if allow_linux_firewall(kind, port) {
                            Outcome::Ready
                        } else {
                            Outcome::Failed
                        }
                    }
                };
                let _ = tell.send(outcome);
                wake();
            });
        Self { done }
    }

    /// An activation that ends when the returned sender says how.
    #[cfg(test)]
    pub fn waiting() -> (Self, mpsc::Sender<Outcome>) {
        let (tell, done) = mpsc::channel();
        (Self { done }, tell)
    }

    /// How it ended, once it has.
    pub fn outcome(&self) -> Option<Outcome> {
        self.done.try_recv().ok()
    }
}

/// True if the driver comes with this copy of Vitral: a `driver` folder
/// beside the sender.
pub fn bundled(program: &Path) -> bool {
    program
        .parent()
        .is_some_and(|dir| dir.join("driver").join("VitralDisplay.inf").is_file())
}

fn run(program: &Path) -> Outcome {
    let installed = elevated(program, "--install-driver", None);
    let Some(restart) = installed else {
        return Outcome::Failed;
    };
    // The driver starts within seconds of its installation.
    for _ in 0..30 {
        if answers(program) {
            return Outcome::Ready;
        }
        thread::sleep(Duration::from_millis(500));
    }
    if restart {
        Outcome::Restart
    } else {
        Outcome::Failed
    }
}

/// Resolves Windows PowerShell from `%SystemRoot%\System32` so an untrusted
/// binary beside the portable exe or in CWD cannot hijack UAC or queries.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn system_powershell() -> PathBuf {
    if let Some(root) = std::env::var_os("SystemRoot") {
        let full = Path::new(&root)
            .join("System32")
            .join(r"WindowsPowerShell\v1.0\powershell.exe");
        if full.is_file() {
            return full;
        }
    }
    PathBuf::from("powershell.exe")
}

/// How long removing Vitral may take, from Windows' permission prompt to
/// its end, before it is reported as failed.
///
/// The sender stops its own removal after 2 minutes (`vitral-windows`'s
/// `uninstall`); the rest leaves time for the prompt.
const REMOVAL_LIMIT: Duration = Duration::from_secs(180);

/// Runs `program` with `arg` as an administrator, which Windows asks the
/// user for, waiting up to `limit` if one is given.
///
/// Returns whether it asks to restart, or `None` if it failed, was refused
/// or did not end within `limit`. The program itself, as an administrator,
/// cannot be stopped from here; only the wait for it ends.
fn elevated(program: &Path, arg: &str, limit: Option<Duration>) -> Option<bool> {
    let script = elevation_script(program, arg);
    let mut command = Command::new(system_powershell());
    command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    hide_window(&mut command);
    let status = match limit {
        Some(limit) => wait_within(&mut command.spawn().ok()?, limit).ok()??,
        None => command.status().ok()?,
    };
    match status.code()? {
        0 => Some(false),
        RESTART => Some(true),
        _ => None,
    }
}

/// Waits up to `limit` for `child` to end.
///
/// Returns its exit status, or `None` if it ran longer than `limit`, in
/// which case `child` is killed.
fn wait_within(child: &mut Child, limit: Duration) -> std::io::Result<Option<ExitStatus>> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if start.elapsed() >= limit {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// The exit code of an installation that asks to restart, as Windows'
/// installers say it.
const RESTART: i32 = 3010;

/// `text` as one PowerShell string literal, in single quotes, whose text is
/// taken as it is. PowerShell ends such a string at any of its single
/// quotes, the typographic ones too (`’` in a folder named "John’s
/// apps"): each is doubled, which stands for itself.
pub fn powershell_quoted(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('\'');
    for c in text.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            quoted.push(c);
        }
        quoted.push(c);
    }
    quoted.push('\'');
    quoted
}

/// The PowerShell line that runs `program` with `arg` as an administrator,
/// waits for it and passes on its exit code; a refusal ends with an error.
fn elevation_script(program: &Path, arg: &str) -> String {
    let quoted = powershell_quoted;
    let (program, arg) = (quoted(&program.to_string_lossy()), quoted(arg));
    format!(
        "$p = Start-Process -FilePath {program} -ArgumentList {arg} -Verb RunAs -Wait \
         -PassThru -WindowStyle Hidden -ErrorAction Stop; exit $p.ExitCode"
    )
}

/// True if a network this computer is on is marked public, where Windows'
/// firewall keeps devices out of programs allowed on private networks only.
/// One public network is enough: a private one may be a virtual network,
/// such as a VPN's, while devices come through the public one.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn network_is_public() -> bool {
    let mut command = Command::new(system_powershell());
    command.args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "(Get-NetConnectionProfile).NetworkCategory",
    ]);
    hide_window(&mut command);
    command
        .output()
        .is_ok_and(|o| any_public(&String::from_utf8_lossy(&o.stdout)))
}

/// True if one of the categories PowerShell listed, one a line, is public.
/// Windows does not translate them.
#[cfg_attr(not(windows), allow(dead_code))]
fn any_public(said: &str) -> bool {
    said.lines()
        .any(|line| line.trim().eq_ignore_ascii_case("public"))
}

/// Shell command run under `pkexec` to open TCP+UDP `port` on Linux.
fn linux_firewall_script(kind: LinuxFirewall, port: u16) -> String {
    match kind {
        LinuxFirewall::Ufw => format!("ufw allow {port}/tcp && ufw allow {port}/udp"),
        LinuxFirewall::Firewalld => format!(
            "firewall-cmd --add-port={port}/tcp --add-port={port}/udp --permanent && firewall-cmd --reload"
        ),
    }
}

#[cfg(target_os = "linux")]
fn allow_linux_firewall(kind: LinuxFirewall, port: u16) -> bool {
    let script = linux_firewall_script(kind, port);
    Command::new("pkexec")
        .args(["sh", "-c", &script])
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(not(target_os = "linux"))]
fn allow_linux_firewall(kind: LinuxFirewall, port: u16) -> bool {
    let _ = linux_firewall_script(kind, port);
    false
}

/// True if the virtual display driver answers.
fn answers(program: &Path) -> bool {
    #[cfg(windows)]
    {
        let _ = program;
        vitral_win32::display_driver::Driver::open().is_ok()
    }
    #[cfg(not(windows))]
    {
        let mut command = Command::new(program);
        command.arg("--can-extend");
        hide_window(&mut command);
        command
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "yes")
    }
}

pub fn hide_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_with_quotes_stay_one_argument() {
        let script = elevation_script(
            Path::new(r"D:\it's here\vitral-windows.exe"),
            "--install-driver",
        );
        assert!(script.contains(r"-FilePath 'D:\it''s here\vitral-windows.exe'"));
        assert!(script.contains("-ArgumentList '--install-driver'"));
        assert!(script.contains("-Verb RunAs"));
        // A typographic apostrophe ends a PowerShell string too.
        let script = elevation_script(
            Path::new("D:\\John\u{2019}s; calc; \u{2018}x\\vitral-windows.exe"),
            "--install-driver",
        );
        assert!(script.contains(
            "-FilePath 'D:\\John\u{2019}\u{2019}s; calc; \u{2018}\u{2018}x\\vitral-windows.exe'"
        ));
    }

    #[cfg(unix)]
    #[test]
    fn a_wait_that_runs_too_long_ends() {
        let mut slow = Command::new("sleep").arg("30").spawn().unwrap();
        let start = Instant::now();
        assert!(wait_within(&mut slow, Duration::from_millis(200))
            .unwrap()
            .is_none());
        assert!(start.elapsed() < Duration::from_secs(10));
        assert!(slow.try_wait().unwrap().is_some(), "killed and reaped");
        let mut quick = Command::new("true").spawn().unwrap();
        let status = wait_within(&mut quick, Duration::from_secs(10)).unwrap();
        assert!(status.is_some_and(|s| s.success()));
    }

    #[test]
    fn one_public_network_is_enough() {
        // Wi-Fi marked public beside a VPN's private network.
        assert!(any_public("Private\r\nPublic\r\n"));
        assert!(any_public("Public"));
        assert!(!any_public("Private\r\nDomainAuthenticated\r\n"));
        assert!(!any_public(""));
    }

    #[test]
    fn linux_firewall_scripts_open_both_tcp_and_udp() {
        let ufw = linux_firewall_script(LinuxFirewall::Ufw, 7421);
        assert!(ufw.contains("7421/tcp") && ufw.contains("7421/udp"));
        let fwd = linux_firewall_script(LinuxFirewall::Firewalld, 7421);
        assert!(fwd.contains("7421/tcp") && fwd.contains("7421/udp") && fwd.contains("--reload"));
    }
}
