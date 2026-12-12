// SPDX-License-Identifier: AGPL-3.0-only
//! Arbitrary payloads through the message decoder.
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    vitral_fuzz::decode(data);
});
