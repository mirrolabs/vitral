// SPDX-License-Identifier: AGPL-3.0-only
//! Hostile message streams against the receiver core.
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let _ = vitral_fuzz::receiver(data);
});
