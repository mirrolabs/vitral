// SPDX-License-Identifier: AGPL-3.0-only
//! Vitral's icon built into a Windows program, so that Explorer, the Start
//! menu, shortcuts and the taskbar show it.
//!
//! The icon is drawn by `src/icon.rs` at each size Windows asks for and
//! written as a compiled resource file (`.res`): one `RT_ICON` resource per
//! size, a 32-bit bitmap with its alpha, and one `RT_GROUP_ICON` that lists
//! them. The MSVC linker takes the `.res` file as an input, so no resource
//! compiler is needed. Elsewhere the build script does nothing.
//!
//! A build script includes this file next to `src/icon.rs`:
//!
//! ```ignore
//! #[path = "src/icon.rs"]
//! mod icon;
//! #[path = "build/windows_icon.rs"]
//! mod windows_icon;
//! fn main() { windows_icon::embed(icon::rgba); }
//! ```

use std::env;
use std::path::PathBuf;

/// The sizes Windows picks from: small and large icons at 100 % to 200 %,
/// and Explorer's largest view.
const SIZES: [usize; 6] = [16, 24, 32, 48, 64, 256];
/// `RT_ICON` and `RT_GROUP_ICON`.
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
/// The group's identifier: Windows shows a program's first icon group.
const GROUP_ID: u16 = 1;
/// `MOVEABLE | PURE | DISCARDABLE`, as resource compilers write for icons.
const ICON_FLAGS: u16 = 0x1010;
const GROUP_FLAGS: u16 = 0x1030;

/// Writes the icon of `draw` (RGBA rows from the top, `side` pixels square)
/// into a `.res` file and has the linker add it to the crate's programs,
/// when building them for Windows with MSVC.
pub fn embed(draw: fn(usize) -> Vec<u8>) {
    let windows = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if !(windows && msvc) {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let res = out.join("vitral-icon.res");
    std::fs::write(&res, resource_file(draw)).expect("writing the icon's resource file");
    println!("cargo:rustc-link-arg-bins={}", res.display());
}

/// The `.res` file: an empty first entry, as the format starts with, then
/// one icon per size and their group.
fn resource_file(draw: fn(usize) -> Vec<u8>) -> Vec<u8> {
    let mut file = Vec::new();
    entry(&mut file, 0, 0, 0, &[]);
    let mut group = Vec::new();
    group.extend_from_slice(&0u16.to_le_bytes());
    group.extend_from_slice(&1u16.to_le_bytes());
    group.extend_from_slice(&(SIZES.len() as u16).to_le_bytes());
    for (n, &side) in SIZES.iter().enumerate() {
        let id = n as u16 + 1;
        let image = bitmap(side, &draw(side));
        entry(&mut file, RT_ICON, id, ICON_FLAGS, &image);
        // A side of 256 is written 0 in a byte.
        let byte_side = (side % 256) as u8;
        group.extend_from_slice(&[byte_side, byte_side, 0, 0]);
        group.extend_from_slice(&1u16.to_le_bytes());
        group.extend_from_slice(&32u16.to_le_bytes());
        group.extend_from_slice(&(image.len() as u32).to_le_bytes());
        group.extend_from_slice(&id.to_le_bytes());
    }
    entry(&mut file, RT_GROUP_ICON, GROUP_ID, GROUP_FLAGS, &group);
    file
}

/// One resource: its header, with its type and name as numbers, then its
/// data, padded to four bytes.
fn entry(file: &mut Vec<u8>, kind: u16, name: u16, flags: u16, data: &[u8]) {
    file.extend_from_slice(&(data.len() as u32).to_le_bytes());
    file.extend_from_slice(&32u32.to_le_bytes());
    file.extend_from_slice(&[0xff, 0xff]);
    file.extend_from_slice(&kind.to_le_bytes());
    file.extend_from_slice(&[0xff, 0xff]);
    file.extend_from_slice(&name.to_le_bytes());
    file.extend_from_slice(&0u32.to_le_bytes());
    file.extend_from_slice(&flags.to_le_bytes());
    // Language neutral.
    file.extend_from_slice(&0u16.to_le_bytes());
    file.extend_from_slice(&0u32.to_le_bytes());
    file.extend_from_slice(&0u32.to_le_bytes());
    file.extend_from_slice(data);
    file.resize(file.len().next_multiple_of(4), 0);
}

/// An icon image: a bitmap header, the pixels as BGRA rows from the bottom,
/// then the transparency mask, a bit set for each pixel fully transparent,
/// for the programs that read the mask rather than the alpha.
fn bitmap(side: usize, rgba: &[u8]) -> Vec<u8> {
    let mask_row = (side.div_ceil(32)) * 4;
    let pixels = side * side * 4;
    let mut image = Vec::with_capacity(40 + pixels + mask_row * side);
    image.extend_from_slice(&40u32.to_le_bytes());
    image.extend_from_slice(&(side as i32).to_le_bytes());
    // The height counts the pixels and the mask.
    image.extend_from_slice(&(2 * side as i32).to_le_bytes());
    image.extend_from_slice(&1u16.to_le_bytes());
    image.extend_from_slice(&32u16.to_le_bytes());
    image.extend_from_slice(&0u32.to_le_bytes());
    image.extend_from_slice(&((pixels + mask_row * side) as u32).to_le_bytes());
    image.extend_from_slice(&[0; 16]);
    for row in rgba.chunks_exact(side * 4).rev() {
        for pixel in row.chunks_exact(4) {
            image.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    for row in rgba.chunks_exact(side * 4).rev() {
        let mut mask = vec![0u8; mask_row];
        for (x, pixel) in row.chunks_exact(4).enumerate() {
            if pixel[3] == 0 {
                mask[x / 8] |= 0x80 >> (x % 8);
            }
        }
        image.extend_from_slice(&mask);
    }
    image
}
