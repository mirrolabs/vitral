// SPDX-License-Identifier: AGPL-3.0-only
//! Installs Vitral's display driver, which extending needs ([`crate::extend`]),
//! from the copy that comes with Vitral: a `driver` folder beside the
//! program, as the Display driver workflow builds it (`drivers/windows`).
//!
//! The driver is signed here, for this computer only, before it is installed
//! (`drivers/windows/sign.ps1`): a certificate is made, signs its files, is
//! trusted by this computer, and loses its private key, so that nothing else
//! can be signed with it. A display driver runs in user mode, so Windows
//! installs it with a signature this computer trusts.
//!
//! The files are first copied where only administrators can change them,
//! and, in packages that carry their fingerprints (set when the package is
//! built), checked against them: a changed copy is refused. It needs an
//! administrator: the application asks Windows for one.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};
use vitral_sender::Result;

/// The driver's files.
const FILES: [&str; 3] = [
    "VitralDisplay.inf",
    "VitralDisplay.dll",
    "VitralDisplay.cat",
];
/// The script that signs them, run by the system's PowerShell.
const SIGN: &str = include_str!("../../../drivers/windows/sign.ps1");
/// The device the driver is installed on.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const HARDWARE_ID: &str = r"Root\VitralDisplay";
/// The fingerprints of the driver files this package holds, as
/// `name=sha256;name=sha256`, set when the package is built.
const FINGERPRINTS: Option<&str> = option_env!("VITRAL_DISPLAY_DRIVER_SHA256");
/// How long the driver may take to answer once installed.
const ANSWERS_WITHIN: Duration = Duration::from_secs(15);

/// The folder of the driver that comes with this program, if it is there.
pub fn bundled() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.join("driver");
    dir.join(FILES[0]).is_file().then_some(dir)
}

/// The fingerprint `list` gives `name`, if any.
fn fingerprint<'a>(list: &'a str, name: &str) -> Option<&'a str> {
    list.split(';')
        .filter_map(|entry| entry.split_once('='))
        .find(|(file, _)| file.trim().eq_ignore_ascii_case(name))
        .map(|(_, hash)| hash.trim())
}

/// Checks the files of `dir` against the fingerprints the package carries.
fn genuine(dir: &Path) -> Result<()> {
    let Some(list) = FINGERPRINTS else {
        say!(
            "this copy carries no fingerprints of its driver; \
             its files are taken as they are"
        );
        return Ok(());
    };
    for name in FILES {
        let wanted = fingerprint(list, name).ok_or(format!("no fingerprint for {name}"))?;
        let bytes = fs::read(dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
        let found = hex(&Sha256::digest(&bytes));
        if !found.eq_ignore_ascii_case(wanted) {
            return Err(format!("{name} is not the driver file this copy came with").into());
        }
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A new folder where only administrators can change what they put:
/// Windows' own temporary folder.
pub(crate) fn staging() -> Result<PathBuf> {
    let root = std::env::var_os("SystemRoot").ok_or("no SystemRoot")?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = Path::new(&root)
        .join("Temp")
        .join(format!("vitral-display-{}-{stamp}", std::process::id()));
    fs::create_dir(&dir)?;
    Ok(dir)
}

/// Installs the driver of `dir`; true if Windows asks to restart.
pub fn install(dir: &Path) -> Result<bool> {
    genuine(dir)?;
    let work = staging()?;
    let installed = install_from(dir, &work);
    let _ = fs::remove_dir_all(&work);
    installed
}

fn install_from(dir: &Path, work: &Path) -> Result<bool> {
    for name in FILES {
        fs::copy(dir.join(name), work.join(name)).map_err(|e| format!("{name}: {e}"))?;
    }
    // Checked again where nobody but an administrator can change them.
    genuine(work)?;
    sign(work)?;
    let restart = system_install(&work.join(FILES[0]))?;
    if !crate::extend::settle(ANSWERS_WITHIN) {
        say!("the display driver is installed, but does not answer yet");
    }
    Ok(restart)
}

/// Signs the driver's files in `work` for this computer (`sign.ps1`).
#[cfg(windows)]
fn sign(work: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    /// No console window for PowerShell.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = work.join("sign.ps1");
    fs::write(&script, SIGN)?;
    let output = std::process::Command::new(crate::firewall::system_powershell())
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
        .arg(&script)
        .arg("-Package")
        .arg(work)
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    // What it did, such as a record it could not make, for the
    // administrator's log.
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        crate::admin_log::append(&format!("sign.ps1: {}", line.trim_end()));
    }
    if output.status.success() {
        return Ok(());
    }
    Err(format!(
        "the display driver could not be signed for this computer: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    )
    .into())
}

#[cfg(not(windows))]
fn sign(_: &Path) -> Result<()> {
    let _ = SIGN;
    Err("drivers are signed on Windows only".into())
}

/// Installs the driver on its device, made if missing.
#[cfg(windows)]
fn system_install(inf: &Path) -> Result<bool> {
    Ok(vitral_win32::devices::install(HARDWARE_ID, inf)?)
}

#[cfg(not(windows))]
fn system_install(_: &Path) -> Result<bool> {
    Err("drivers are installed on Windows only".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fingerprint_is_found_by_its_file() {
        let list = "VitralDisplay.inf=aa11; VitralDisplay.dll = bb22;VitralDisplay.cat=cc33";
        assert_eq!(fingerprint(list, "VitralDisplay.inf"), Some("aa11"));
        assert_eq!(fingerprint(list, "vitraldisplay.dll"), Some("bb22"));
        assert_eq!(fingerprint(list, "VitralDisplay.cat"), Some("cc33"));
        assert_eq!(fingerprint(list, "other.sys"), None);
        assert_eq!(fingerprint("", "VitralDisplay.inf"), None);
    }

    #[test]
    fn the_signing_script_is_the_one_in_the_driver_folder() {
        assert!(SIGN.contains("-DeleteKey"));
        assert!(SIGN.contains("VitralDisplay.cat"));
    }
}
