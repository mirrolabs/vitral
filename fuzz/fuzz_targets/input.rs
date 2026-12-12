// SPDX-License-Identifier: AGPL-3.0-only
//! A hostile receiver's input against a sender, a pen's above all.
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    vitral_fuzz::input(data);
});
