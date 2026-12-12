// SPDX-License-Identifier: AGPL-3.0-only
//! Lets devices reach Vitral's programs through Windows' firewall, on
//! private networks, and on public ones too while the computer is on one
//! (a home network Windows marked public): the sender and the receiver
//! beside this program, each by its path.
//!
//! Every rule the firewall kept for these programs is removed first, by
//! name whatever folder it was made for, and by path, so that the rule
//! added here is the only one. These are Vitral's own rules from any copy,
//! and the rules Windows made when it asked the user, such as a block left
//! by a refused prompt. Each copy unzipped or updated elsewhere would
//! otherwise leave its rules behind. It needs an administrator, through the
//! system's own tool (netsh).

use std::path::{Path, PathBuf};
use std::process::Command;

use vitral_sender::Result;

/// The programs that devices connect to.
pub(crate) const PROGRAMS: [&str; 2] = ["vitral-windows.exe", "vitral-receiver.exe"];

/// The programs of `dir` that devices connect to, and that are there.
fn programs(dir: &Path) -> Vec<PathBuf> {
    PROGRAMS
        .iter()
        .map(|name| dir.join(name))
        .filter(|path| path.is_file())
        .collect()
}

/// The names of the firewall's rules for the program `stem`, its file name
/// without `.exe`.
///
/// The names are:
/// 1. Vitral's own rule, `Vitral (<stem>)`;
/// 2. and 3. the rules Windows makes when it asks the user about the
///    program, named after the program's file, without and with `.exe`.
pub(crate) fn rule_names(stem: &str) -> [String; 3] {
    [
        format!("Vitral ({stem})"),
        stem.to_owned(),
        format!("{stem}.exe"),
    ]
}

/// The lines given to netsh for `program`: remove its rules, by name and by
/// path, then allow it in on private networks, and on public ones if
/// `public`.
///
/// The last line adds the rule; each line before it removes rules, and may
/// find none.
fn commands(program: &Path, public: bool) -> Vec<Vec<String>> {
    let path = format!("program={}", program.display());
    let stem = program
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let netsh = |rest: &[&str]| -> Vec<String> {
        ["advfirewall", "firewall"]
            .iter()
            .chain(rest)
            .map(|s| (*s).to_owned())
            .collect()
    };
    let names = rule_names(&stem);
    let mut lines: Vec<Vec<String>> = names
        .iter()
        .map(|name| netsh(&["delete", "rule", &format!("name={name}")]))
        .collect();
    lines.push(netsh(&["delete", "rule", "name=all", &path]));
    let mut add = netsh(&["add", "rule"]);
    let [own, ..] = names;
    add.extend([
        format!("name={own}"),
        "dir=in".into(),
        "action=allow".into(),
        path,
    ]);
    let profile = if public {
        "profile=private,public"
    } else {
        "profile=private"
    };
    add.extend(["enable=yes".into(), profile.into()]);
    lines.push(add);
    lines
}

/// Resolves a Windows system executable under `%SystemRoot%\System32` so a
/// dropped binary beside the portable exe or in CWD cannot hijack elevated runs.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn system_tool(relative: &str, fallback: &str) -> PathBuf {
    if let Some(root) = std::env::var_os("SystemRoot") {
        let full = Path::new(&root).join("System32").join(relative);
        if full.is_file() {
            return full;
        }
    }
    PathBuf::from(fallback)
}

/// Resolves Windows PowerShell from `%SystemRoot%\System32`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn system_powershell() -> PathBuf {
    system_tool(r"WindowsPowerShell\v1.0\powershell.exe", "powershell.exe")
}

/// Allows the programs beside this one through the firewall, on private
/// networks, and on public ones while the computer is on one; true if on
/// public ones too.
pub fn allow() -> Result<bool> {
    let dir = std::env::current_exe()?
        .parent()
        .ok_or("this program has no folder")?
        .to_path_buf();
    let public = on_public_network();
    let netsh = system_tool("netsh.exe", "netsh");
    for program in programs(&dir) {
        let mut lines = commands(&program, public);
        let add = lines.pop().ok_or("no firewall rule to add")?;
        for delete in lines {
            // There may be no rule to remove.
            let _ = Command::new(&netsh).args(&delete).output();
        }
        let added = Command::new(&netsh).args(&add).output()?;
        if !added.status.success() {
            return Err(format!(
                "the firewall refused a rule for {}: {}",
                program.display(),
                String::from_utf8_lossy(&added.stdout).trim()
            )
            .into());
        }
    }
    Ok(public)
}

/// True if a network this computer is on is marked public.
fn on_public_network() -> bool {
    Command::new(system_powershell())
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-NetConnectionProfile).NetworkCategory",
        ])
        .output()
        .is_ok_and(|o| any_public(&String::from_utf8_lossy(&o.stdout)))
}

/// True if one of the categories PowerShell listed, one a line, is public.
/// Windows does not translate them.
fn any_public(said: &str) -> bool {
    said.lines()
        .any(|line| line.trim().eq_ignore_ascii_case("public"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_name_the_program_and_its_networks() {
        let program = Path::new("Vitral app").join("vitral-windows.exe");
        let public = commands(&program, true);
        assert!(public[4].contains(&"profile=private,public".to_owned()));
        let lines = commands(&program, false);
        assert_eq!(lines.len(), 5);
        let add = &lines[4];
        assert_eq!(add[..4], ["advfirewall", "firewall", "add", "rule"]);
        assert!(add.contains(&"name=Vitral (vitral-windows)".to_owned()));
        assert!(add.contains(&format!("program={}", program.display())));
        assert!(add.contains(&"profile=private".to_owned()));
        assert!(add.contains(&"dir=in".to_owned()) && add.contains(&"action=allow".to_owned()));
    }

    #[test]
    fn earlier_rules_go_first_by_name_and_by_path() {
        let program = Path::new(r"C:\Vitral 2").join("vitral-receiver.exe");
        let lines = commands(&program, false);
        for line in &lines[..4] {
            assert_eq!(line[..4], ["advfirewall", "firewall", "delete", "rule"]);
        }
        // By name alone, whatever folder each rule was made for.
        assert_eq!(lines[0][4..], ["name=Vitral (vitral-receiver)"]);
        assert_eq!(lines[1][4..], ["name=vitral-receiver"]);
        assert_eq!(lines[2][4..], ["name=vitral-receiver.exe"]);
        assert_eq!(
            lines[3][4..],
            [
                "name=all".to_owned(),
                format!("program={}", program.display())
            ]
        );
    }

    #[test]
    fn rule_names_are_vitral_s_and_those_of_windows_prompts() {
        assert_eq!(
            rule_names("vitral-windows"),
            [
                "Vitral (vitral-windows)",
                "vitral-windows",
                "vitral-windows.exe"
            ]
        );
    }

    #[test]
    fn one_public_network_is_enough() {
        assert!(any_public("Private\r\nPublic\r\n"));
        assert!(!any_public("Private\r\nDomainAuthenticated\r\n"));
    }

    #[cfg(windows)]
    #[test]
    fn system_tools_resolve_inside_system32() {
        let ps = system_powershell();
        assert!(ps.is_absolute(), "{}", ps.display());
        assert!(
            ps.to_string_lossy()
                .to_ascii_lowercase()
                .contains(r"\system32\windowspowershell\"),
            "{}",
            ps.display()
        );
        let netsh = system_tool("netsh.exe", "netsh");
        assert!(netsh.is_absolute(), "{}", netsh.display());
    }
}
