// SPDX-License-Identifier: AGPL-3.0-only
//! Arbitrary engine calls, checked against a reference model.
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let _ = vitral_fuzz::session(data);
});
