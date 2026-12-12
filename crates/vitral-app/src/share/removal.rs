// SPDX-License-Identifier: AGPL-3.0-only
//! Removing Vitral from this computer (Windows): sharing stops, and the
//! sender, as an administrator, removes the display driver, its
//! certificate and Vitral's firewall rules (`vitral-windows --uninstall`).
//! Once it is done, the driver is asked again, so that the window offers
//! what is left: mirroring, and activating the extra screens again.

use super::{Sender, Share};
use crate::activation::{Activation, Job, Outcome};
use crate::runner;

impl Share {
    /// True where there is something to remove: Windows' sender.
    pub fn removable(&self) -> bool {
        Sender::HERE == Sender::Windows
    }

    /// Stops sharing, then starts removing Vitral from this computer;
    /// Windows asks the user's permission.
    ///
    /// Nothing starts while a removal runs. A removal reports how it ended
    /// within 3 minutes (`activation`), after which it may be tried again.
    pub fn remove_from_computer(&mut self, wake: impl Fn() + Send + 'static) {
        if self.removing() {
            return;
        }
        let Some(program) = runner::locate(Sender::HERE.program()) else {
            self.removed = Some(Outcome::Failed);
            return;
        };
        self.stop();
        // The sender removes its displays as it ends, while the driver
        // still answers.
        self.finish_stopping();
        self.removed = None;
        self.activated = None;
        self.removal = Some(Activation::start(program, Job::Uninstall, wake));
    }

    /// True while Vitral is being removed.
    pub fn removing(&self) -> bool {
        self.removal.is_some()
    }

    /// Takes in how a removal ended.
    pub(super) fn follow_removal(&mut self, wake: impl Fn() + Send + 'static) {
        let Some(outcome) = self.removal.as_ref().and_then(Activation::outcome) else {
            return;
        };
        self.removal = None;
        self.removed = Some(outcome);
        if outcome != Outcome::Failed {
            self.find_driver(wake);
        }
    }
}
