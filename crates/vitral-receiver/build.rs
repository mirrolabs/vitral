// SPDX-License-Identifier: AGPL-3.0-only
//! Builds Vitral's icon into the Windows program.

#[path = "../vitral-app/src/icon.rs"]
mod icon;
#[path = "../vitral-app/build/windows_icon.rs"]
mod windows_icon;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../vitral-app/src/icon.rs");
    println!("cargo:rerun-if-changed=../vitral-app/build/windows_icon.rs");
    windows_icon::embed(icon::rgba);
}
