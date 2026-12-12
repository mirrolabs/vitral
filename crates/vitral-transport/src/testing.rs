// SPDX-License-Identifier: AGPL-3.0-only
//! Helpers shared by the unit tests of the crate.

use std::io;

use crate::secure::Pairing;

/// Pairing with a fixed code: a receiver shows it, a sender types it.
pub(crate) struct Code(pub(crate) &'static str);

impl Pairing for Code {
    fn new_code(&mut self) -> io::Result<String> {
        Ok(self.0.to_owned())
    }
    fn show_code(&mut self, _code: &str) {}
    fn ask_code(&mut self) -> io::Result<String> {
        Ok(self.0.to_owned())
    }
}
