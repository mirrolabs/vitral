// SPDX-License-Identifier: AGPL-3.0-only
//! Arbitrary cursor datagrams and audio lane bytes through their openers.
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    vitral_fuzz::cursor_lane(data);
});
