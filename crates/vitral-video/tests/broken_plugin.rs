// SPDX-License-Identifier: AGPL-3.0-only
//! An encoder that GStreamer's registry lists but whose plugin no longer
//! loads, as NVIDIA's after a driver update without a restart: it is neither
//! offered nor tried, and GStreamer prints no critical message for it.
//!
//! The registry keeps a plugin's elements while the plugin's file keeps its
//! size and time. The test copies x265's plugin into a directory of its own,
//! has a child process scan it into a registry of its own, then overwrites
//! the copy with zeros of the same size and time: a second child then finds
//! `x265enc` listed and cannot load it. Skipped where x265's plugin is not
//! installed.

#![cfg(all(target_os = "linux", feature = "gstreamer"))]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use gstreamer as gst;
use gstreamer::prelude::*;
use vitral_proto::Codec;
use vitral_video::{Acceleration, Encoder, EncoderConfig, VideoError};

/// Set in the children: what they check.
const CHILD: &str = "VITRAL_TEST_BROKEN_PLUGIN";
const TEST: &str = "an_encoder_whose_plugin_does_not_load_is_neither_offered_nor_tried";

#[test]
fn an_encoder_whose_plugin_does_not_load_is_neither_offered_nor_tried() {
    match std::env::var(CHILD).as_deref() {
        Ok("scan") => return scanned(),
        Ok("broken") => return broken(),
        _ => {}
    }
    gst::init().unwrap();
    let Some(plugin) = gst::ElementFactory::find("x265enc")
        .and_then(|f| f.plugin())
        .and_then(|p| p.filename())
    else {
        eprintln!("no x265enc here; skipped");
        return;
    };
    let dir = std::env::temp_dir().join(format!("vitral-broken-plugin-{}", std::process::id()));
    let plugins = dir.join("plugins");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&plugins).unwrap();
    let copy = mirror(&plugin, &plugins);
    child(&dir, "scan");
    // Zeros of the same size and time: the registry keeps listing it.
    let file = fs::File::options().write(true).open(&copy).unwrap();
    let modified = file.metadata().unwrap().modified().unwrap();
    let size = file.metadata().unwrap().len() as usize;
    fs::write(&copy, vec![0u8; size]).unwrap();
    file.set_modified(modified).unwrap();
    drop(file);
    let stderr = child(&dir, "broken");
    let _ = fs::remove_dir_all(&dir);
    assert!(!stderr.contains("CRITICAL"), "{stderr}");
}

/// Links every plugin next to `plugin` into `to`, and copies `plugin`
/// itself; returns the copy.
fn mirror(plugin: &Path, to: &Path) -> PathBuf {
    let from = plugin.parent().unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "so") && path != plugin {
            std::os::unix::fs::symlink(&path, to.join(entry.file_name())).unwrap();
        }
    }
    let copy = to.join(plugin.file_name().unwrap());
    fs::copy(plugin, &copy).unwrap();
    copy
}

/// Runs this test again in a child that checks `what`, with the registry
/// and the plugins of `dir`; returns what it printed on stderr.
fn child(dir: &Path, what: &str) -> String {
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", TEST, "--nocapture", "--test-threads=1"])
        .env(CHILD, what)
        .env("GST_REGISTRY", dir.join("registry.bin"))
        .env("GST_PLUGIN_SYSTEM_PATH", dir.join("plugins"))
        .env_remove("GST_PLUGIN_PATH")
        .env("VITRAL_VIDEO_ENCODER", "x265")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{what}: {stdout}\n{stderr}");
    assert!(stdout.contains("1 passed"), "{what}: {stdout}");
    stderr
}

/// The first child: x265 loads, and HEVC is offered.
fn scanned() {
    assert!(Encoder::available(Codec::Hevc, Acceleration::AllowSoftware));
}

/// The second child: x265 is listed, but neither offered nor tried.
fn broken() {
    gst::init().unwrap();
    assert!(gst::ElementFactory::find("x265enc").is_some());
    assert!(!Encoder::available(
        Codec::Hevc,
        Acceleration::AllowSoftware
    ));
    let config = EncoderConfig::new(Codec::Hevc, 64, 64, 30, Acceleration::AllowSoftware);
    assert!(matches!(
        Encoder::new(config),
        Err(VideoError::Unavailable(Codec::Hevc))
    ));
    // Asked again, as by the next receiver: the answer is kept.
    assert!(!Encoder::available(
        Codec::Hevc,
        Acceleration::AllowSoftware
    ));
}
