// SPDX-License-Identifier: AGPL-3.0-only
//! Asks Windows to mark what the sender sends to devices for the Wi-Fi's
//! fast lane: a QoS policy of the system for this program's UDP traffic,
//! the links of devices, at DSCP 34 (AF41, interactive video), which access
//! points give their video queue (RFC 8325). On a crowded Wi-Fi, frames and
//! acknowledgements then pass before downloads and streams. It needs an
//! administrator, as the firewall's rules do ([`crate::firewall`]), and is
//! set in the same step, so Windows asks the user nothing more. A computer
//! outside a domain applies such a policy only when told not to wait for
//! its network to be identified as a domain's ("Do not use NLA"). Where
//! Windows refuses, the sender works as before, and says so.

use std::process::Command;

/// The policy's name, the program it applies to, and its marking.
///
/// Windows refuses a policy name with any of `\()/#*[]`.
pub(crate) const NAME: &str = "Vitral-vitral-windows";
const PROGRAM: &str = "vitral-windows.exe";
/// AF41, the video queue, not the voice queue: a device's own messages,
/// its acknowledgements and its fingers, go up in the best-effort queue,
/// and a link's pictures in the voice queue, whose turn on the air comes
/// first and most often, can keep them waiting while a film plays.
const DSCP: u8 = 34;

/// The PowerShell lines that set the policy, replacing any of the same
/// name, and let it apply outside a domain. Built of this module's own
/// constants only.
fn script() -> String {
    format!(
        "$ErrorActionPreference = 'Stop'; \
         $key = 'HKLM:\\SYSTEM\\CurrentControlSet\\Services\\Tcpip\\QoS'; \
         if (-not (Test-Path $key)) {{ New-Item -Path $key -Force | Out-Null }}; \
         Set-ItemProperty -Path $key -Name 'Do not use NLA' -Value '1' -Type String; \
         Remove-NetQosPolicy -Name '{NAME}' -Confirm:$false -ErrorAction SilentlyContinue; \
         New-NetQosPolicy -Name '{NAME}' -AppPathNameMatchCondition '{PROGRAM}' \
         -IPProtocolMatchCondition UDP -DSCPAction {DSCP} -NetworkProfile All | Out-Null"
    )
}

/// Sets the policy; an error says why Windows refused it.
pub fn mark() -> Result<(), String> {
    let output = Command::new(crate::firewall::system_powershell())
        .args(["-NoProfile", "-NonInteractive", "-Command", &script()])
        .output()
        .map_err(|e| format!("the Wi-Fi's fast lane was not asked for: {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!(
        "Windows did not mark the links for the Wi-Fi's fast lane: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_policy_marks_this_programs_udp_for_the_video_queue() {
        let script = script();
        assert!(script.contains("-AppPathNameMatchCondition 'vitral-windows.exe'"));
        assert!(script.contains("-IPProtocolMatchCondition UDP -DSCPAction 34"));
        // One policy of that name: an earlier one is replaced.
        assert!(script.find("Remove-NetQosPolicy") < script.find("New-NetQosPolicy"));
        assert!(script.contains("'Do not use NLA' -Value '1'"));
    }

    #[test]
    fn the_policy_name_is_one_windows_accepts() {
        assert!(!NAME.contains(['\\', '(', ')', '/', '#', '*', '[', ']']));
        assert!(script().contains(&format!("New-NetQosPolicy -Name '{NAME}'")));
    }
}
