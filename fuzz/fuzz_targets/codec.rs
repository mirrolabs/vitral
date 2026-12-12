// SPDX-License-Identifier: AGPL-3.0-only
//! Arbitrary pixel data through the raw and LZ4 decoders.
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    vitral_fuzz::codec(data);
});
