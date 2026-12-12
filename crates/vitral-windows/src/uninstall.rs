// SPDX-License-Identifier: AGPL-3.0-only
//! Removes from this computer what Vitral installed on it
//! (`--uninstall`, as an administrator): the displays it shows first, then,
//! through the system's PowerShell (`drivers/windows/uninstall.ps1`), the
//! display driver's devices and package, the certificate made for it on
//! this computer, the firewall's rules for Vitral's programs and its
//! network policy. The application asks for it from its advanced options;
//! deleting Vitral's folder then leaves nothing behind.

use std::fs;
#[cfg(windows)]
use std::path::Path;
#[cfg(windows)]
use std::process::Stdio;
use std::process::{Child, ExitStatus};
use std::time::{Duration, Instant};

use vitral_sender::Result;

/// The script that removes them, run by the system's PowerShell.
const SCRIPT: &str = include_str!("../../../drivers/windows/uninstall.ps1");

/// The exit code of a removal that Windows finishes after a restart, as
/// Windows' installers say it.
const RESTART: i32 = 3010;

/// How long PowerShell may take to remove everything before it is stopped.
///
/// Each step takes seconds where Windows answers; the application waits
/// longer than this for the whole removal (`vitral-app`'s activation).
const LIMIT: Duration = Duration::from_secs(120);

/// Removes what Vitral installed; true if Windows finishes after a restart.
pub fn run() -> Result<bool> {
    // The displays go while the driver still answers.
    crate::extend::remove();
    let work = crate::driver::staging()?;
    let done = run_in(&work);
    let _ = fs::remove_dir_all(&work);
    done
}

/// Runs the script from `work`, a folder only administrators change, for
/// the copy of Vitral this program belongs to.
#[cfg(windows)]
fn run_in(work: &Path) -> Result<bool> {
    use std::os::windows::process::CommandExt;
    /// No console window for PowerShell.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = work.join("uninstall.ps1");
    fs::write(&script, SCRIPT)?;
    let mut command = std::process::Command::new(crate::firewall::system_powershell());
    command
        // Its own modules: a module path PowerShell 7 left in the
        // environment hides the certificate drive from Windows PowerShell.
        .env_remove("PSModulePath")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script);
    // The rules made by path for this copy's programs go too.
    if let Some(folder) = std::env::current_exe()?.parent() {
        command.arg("-Folder").arg(folder);
    }
    let mut child = command
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let said = [
        child.stdout.take().map(|out| pass_on(out, "")),
        child.stderr.take().map(|err| pass_on(err, "PowerShell: ")),
    ];
    let waited = wait_within(&mut child, LIMIT)?;
    if waited.is_some() {
        // The pipes close as PowerShell ends.
        for reader in said.into_iter().flatten() {
            let _ = reader.join();
        }
    }
    let Some(status) = waited else {
        return Err(format!(
            "removing Vitral did not end within {} seconds and was stopped; try again",
            LIMIT.as_secs()
        )
        .into());
    };
    match status.code() {
        Some(0) => Ok(false),
        Some(RESTART) => Ok(true),
        _ => Err(
            "not everything Vitral installed could be removed; the lines above say what is left"
                .into(),
        ),
    }
}

/// Passes on each line `from` says, after `prefix`, to this program's log
/// and the administrator's ([`crate::admin_log`]), in a thread of its own.
#[cfg(windows)]
fn pass_on(
    from: impl std::io::Read + Send + 'static,
    prefix: &'static str,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        each_line(from, |line| {
            crate::admin_log::say(&format!("{prefix}{line}"));
        });
    })
}

/// Calls `say` with each line of `from`, until it ends.
///
/// PowerShell writes in the console's code page, not UTF-8, so a line is
/// decoded lossily: reading stops only at the end, never on a line it
/// cannot decode, which would leave PowerShell blocked on a full pipe.
#[cfg_attr(not(windows), allow(dead_code))]
fn each_line(from: impl std::io::Read, mut say: impl FnMut(&str)) {
    use std::io::BufRead;
    let mut reader = std::io::BufReader::new(from);
    let mut line = Vec::new();
    while matches!(reader.read_until(b'\n', &mut line), Ok(n) if n > 0) {
        say(String::from_utf8_lossy(&line).trim_end());
        line.clear();
    }
}

#[cfg(not(windows))]
fn run_in(_: &std::path::Path) -> Result<bool> {
    let _ = (SCRIPT, RESTART, LIMIT);
    Err("Vitral installs nothing to remove outside Windows".into())
}

/// Waits up to `limit` for `child` to end.
///
/// Returns its exit status, or `None` if it ran longer than `limit`, in
/// which case `child` is killed.
#[cfg_attr(not(windows), allow(dead_code))]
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
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value of the PowerShell line `$name = '...'` in `script`.
    fn quoted<'a>(script: &'a str, name: &str) -> &'a str {
        let line = script
            .lines()
            .find(|l| l.trim_start().starts_with(&format!("${name} = '")))
            .unwrap_or_else(|| panic!("no ${name}"));
        line.split('\'').nth(1).unwrap()
    }

    #[test]
    fn the_certificate_removed_is_the_one_signing_made() {
        let sign = include_str!("../../../drivers/windows/sign.ps1");
        assert_eq!(quoted(SCRIPT, "subject"), quoted(sign, "subject"));
        // Matched exactly, by its recorded thumbprint.
        assert!(SCRIPT.contains("-ceq $subject"));
        assert!(sign.contains("-Name 'DriverCertificate'"));
        assert!(SCRIPT.contains("-Name 'DriverCertificate'"));
        assert_eq!(quoted(SCRIPT, "record"), quoted(sign, "record"));
        // Or by the name signing gives it, where the record is refused.
        assert_eq!(quoted(SCRIPT, "marker"), quoted(sign, "marker"));
        assert!(sign.contains(".FriendlyName = $marker"));
        assert!(SCRIPT.contains(".FriendlyName -ceq $marker"));
        assert!(SCRIPT.contains("$_.Issuer -ceq $subject"));
    }

    #[test]
    fn the_driver_removed_is_the_one_installed() {
        assert_eq!(quoted(SCRIPT, "hardwareId"), crate::driver::HARDWARE_ID);
        assert!(SCRIPT.contains("'VitralDisplay.inf'"));
    }

    #[test]
    fn every_rule_and_policy_vitral_makes_is_removed() {
        for program in crate::firewall::PROGRAMS {
            let stem = program.trim_end_matches(".exe");
            for name in crate::firewall::rule_names(stem) {
                assert!(SCRIPT.contains(&format!("'{name}'")), "{name}");
            }
            assert!(SCRIPT.contains(&format!("'{program}'")), "{program}");
        }
        assert_eq!(quoted(SCRIPT, "qos"), crate::qos::NAME);
    }

    #[test]
    fn the_firewall_is_not_scanned_with_its_slow_cmdlets() {
        for slow in ["Get-NetFirewallRule", "Get-NetFirewallApplicationFilter"] {
            assert!(!SCRIPT.contains(slow), "{slow}");
        }
        assert!(SCRIPT.contains("advfirewall firewall delete rule \"name=$name\""));
    }

    #[test]
    fn every_line_is_read_even_one_not_in_utf8() {
        let said: &[u8] = b"removed \xa0 rules\r\nno rule\nlast";
        let mut lines = Vec::new();
        each_line(said, |line| lines.push(line.to_owned()));
        assert_eq!(lines, ["removed \u{fffd} rules", "no rule", "last"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_program_running_too_long_is_stopped() {
        let mut slow = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let start = Instant::now();
        assert!(wait_within(&mut slow, Duration::from_millis(200))
            .unwrap()
            .is_none());
        assert!(start.elapsed() < Duration::from_secs(10));
        assert!(slow.try_wait().unwrap().is_some(), "killed and reaped");
        let mut quick = std::process::Command::new("true").spawn().unwrap();
        let status = wait_within(&mut quick, Duration::from_secs(10)).unwrap();
        assert!(status.is_some_and(|s| s.success()));
    }
}
