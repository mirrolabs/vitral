// SPDX-License-Identifier: AGPL-3.0-only
//! Letting devices through Windows' or Linux's firewall, looking whether they
//! can get through ([`crate::network_check`]), and tracking USB / ADB links.

use super::{Sender, Share, Target};
use crate::activation::{Activation, Job};
use crate::network_check::Check;
use crate::runner;
use crate::usb_connect::port_from_address;

/// How often the firewall is looked at again while no device connected.
const LOOK_AGAIN: std::time::Duration = std::time::Duration::from_secs(10);

impl Share {
    /// Listening port of the active browser sharing session (default 7421).
    pub fn web_port(&self) -> u16 {
        let address = self.sharing.as_ref().and_then(|s| s.address.as_deref());
        port_from_address(address)
    }

    /// Starts letting devices through the firewall (Windows UAC or Linux
    /// `pkexec`); they are looked at again once it ends.
    pub fn allow_network(&mut self, wake: impl Fn() + Send + 'static) {
        let Some(program) = runner::locate(Sender::HERE.program()) else {
            return;
        };
        let port = self.web_port();
        let job = match Sender::HERE {
            Sender::Windows => Job::Network,
            Sender::Display => {
                let Some(fw) = self.network_seen.seen().and_then(|s| s.linux_firewall) else {
                    return;
                };
                Job::LinuxFirewall(fw, port)
            }
        };
        self.network_done = None;
        self.network = Some(Activation::start(program, job, wake));
    }

    /// Starts looking whether devices can reach the sender (Windows & Linux).
    pub(super) fn check_network(&mut self, wake: impl Fn() + Send + 'static) {
        if let Some(program) = runner::locate(Sender::HERE.program()) {
            let program = std::path::absolute(&program).unwrap_or(program);
            self.network_seen = Check::start(program, self.web_port(), wake);
        }
    }

    /// Looks at the firewall again now and then while sharing and no device
    /// has connected (or while blocked), so that what is shown stays true.
    pub fn keep_checking_network(&mut self, wake: impl Fn() + Send + 'static) {
        let waiting = self.sharing.as_ref().is_some_and(|s| {
            s.target == Target::Browsers
                && (!s.devices.iter().any(|d| d.connected)
                    || self.network_seen.seen().and_then(|n| n.allowed) == Some(false))
        });
        if !waiting || self.network.is_some() || !self.network_seen.older_than(LOOK_AGAIN) {
            return;
        }
        if let Some(program) = runner::locate(Sender::HERE.program()) {
            let program = std::path::absolute(&program).unwrap_or(program);
            self.network_seen.again(program, self.web_port(), wake);
        }
    }

    /// True while devices are being let through the firewall.
    pub fn allowing_network(&self) -> bool {
        self.network.is_some()
    }

    /// Polls USB tethering & Android ADB devices while sharing to browsers.
    pub fn keep_checking_usb(&mut self, wake: impl Fn() + Send + 'static) {
        let Some(sharing) = &self.sharing else {
            return;
        };
        if sharing.target != Target::Browsers {
            return;
        }
        let address = sharing.address.as_deref();
        let port = port_from_address(address);
        self.usb.update(port, address, wake);
    }

    /// One-click opens Vitral on a detected Android ADB device over USB.
    pub fn open_usb_adb(
        &mut self,
        serial: String,
        model: String,
        wake: impl Fn() + Send + 'static,
    ) {
        let port = self.web_port();
        self.usb.open_on_device(serial, model, port, wake);
    }

    /// One-click installs `adb` (`Google.PlatformTools`) via `winget` on Windows.
    pub fn install_usb_adb(&mut self, wake: impl Fn() + Send + 'static) {
        self.usb.install_adb(wake);
    }
}
