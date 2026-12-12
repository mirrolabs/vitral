// SPDX-License-Identifier: AGPL-3.0-only
//! Whether each encoder coded a picture, remembered between runs: trying
//! them all took a PC's sender some 4.8 s at every start, and the devices
//! that reconnected waited for it before their first picture. The result
//! from the last run is taken at once, and each encoder is tried again
//! meanwhile, for the next run: a driver may have changed since. One that
//! was taken and then does not start gives way to another codec, as one
//! that fails does ([`crate::Encoder::new`] errors). Kept in a file of the
//! user's (`%LOCALAPPDATA%\Vitral\encoders.txt`), a line an encoder:
//! `Hevc hardware Intel(R) Hardware H265 Encoder MFT=yes`.

#![cfg_attr(not(windows), allow(dead_code))]

use std::fs;
use std::path::PathBuf;

fn file() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("Vitral").join("encoders.txt"))
}

/// What names an encoder tried: its codec, whether on the processor, and
/// the system's encoders (`names`, and the one asked for, if any), so that
/// another card or driver is tried anew.
pub(crate) fn key(codec: &str, software: bool, names: &[String], only: Option<&str>) -> String {
    let way = if software { "software" } else { "hardware" };
    let mut key = format!("{codec} {way} {}", names.join(" | "));
    if let Some(only) = only {
        key.push_str(&format!(" (asked: {only})"));
    }
    key.replace(['=', '\n', '\r'], "-")
}

/// Whether the encoder `key` names coded a picture in the last run.
pub(crate) fn remembered(key: &str) -> Option<bool> {
    value(&fs::read_to_string(file()?).ok()?, key)
}

/// Remembers whether the encoder `key` names coded a picture.
pub(crate) fn remember(key: &str, works: bool) {
    let Some(path) = file() else {
        return;
    };
    let before = fs::read_to_string(&path).unwrap_or_default();
    if value(&before, key) == Some(works) {
        return;
    }
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(&path, with(&before, key, works));
}

fn value(text: &str, key: &str) -> Option<bool> {
    let (_, v) = text
        .lines()
        .filter_map(|line| line.rsplit_once('='))
        .find(|(k, _)| k.trim() == key)?;
    match v.trim() {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

fn with(text: &str, key: &str, works: bool) -> String {
    let mut lines: Vec<String> = text
        .lines()
        .filter(|line| line.rsplit_once('=').is_none_or(|(k, _)| k.trim() != key))
        .map(str::to_owned)
        .collect();
    lines.push(format!("{key}={}", if works { "yes" } else { "no" }));
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_encoder_is_remembered_by_its_codec_and_the_systems_encoders() {
        let intel = vec!["Intel(R) Hardware H265 Encoder MFT".to_owned()];
        let hevc = key("Hevc", false, &intel, None);
        let h264 = key("H264", false, &intel, None);
        let text = with("", &hevc, true);
        let text = with(&text, &h264, false);
        let text = with(&text, &hevc, true);
        assert_eq!(value(&text, &hevc), Some(true));
        assert_eq!(value(&text, &h264), Some(false));
        assert_eq!(text.lines().count(), 2);
        // Another card, or one asked for: tried anew.
        let nvidia = vec!["NVIDIA HEVC Encoder MFT".to_owned()];
        assert_eq!(value(&text, &key("Hevc", false, &nvidia, None)), None);
        assert_eq!(
            value(&text, &key("Hevc", false, &intel, Some("nvidia"))),
            None
        );
        // A name with an equals sign does not break the line.
        assert!(!key("Av1", false, &["a=b".to_owned()], None).contains('='));
    }
}
