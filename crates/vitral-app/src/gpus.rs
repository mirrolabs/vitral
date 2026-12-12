// SPDX-License-Identifier: AGPL-3.0-only
//! The graphics cards whose encoders can code video areas, for a computer
//! that has more than one, as a laptop with Intel and NVIDIA graphics. The
//! sender lists its encoders (`--list-video-encoders`); the one chosen is
//! named to it in `VITRAL_VIDEO_ENCODER`.

/// The variable that names the encoder to the sender.
pub const VARIABLE: &str = "VITRAL_VIDEO_ENCODER";

/// A graphics card, as offered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gpu {
    /// What the window shows, such as "NVIDIA".
    pub label: String,
    /// What the sender is told: a part of its encoders' names (Windows)
    /// or the start of their element names (GStreamer).
    pub value: String,
}

/// The card an encoder belongs to: by the vendor in its name, as Windows
/// names them ("NVIDIA H.264 Encoder MFT"), or by GStreamer's element
/// families (`nv…` for NVIDIA, `va…` for VA-API, which Intel and AMD use).
pub fn card(encoder: &str) -> Gpu {
    let lower = encoder.to_lowercase();
    let (label, value) = if lower.contains("nvidia") {
        ("NVIDIA", "nvidia")
    } else if lower.contains("intel") {
        ("Intel", "intel")
    } else if lower.contains("amd") {
        ("AMD", "amd")
    } else if lower.starts_with("nv") {
        ("NVIDIA", "nv")
    } else if lower.starts_with("va") {
        ("Intel · AMD", "va")
    } else {
        (encoder, encoder)
    };
    Gpu {
        label: label.to_owned(),
        value: value.to_owned(),
    }
}

/// The cards of `encoders`, once each, in their order.
pub fn cards(encoders: &[String]) -> Vec<Gpu> {
    let mut found: Vec<Gpu> = Vec::new();
    for gpu in encoders.iter().map(|e| card(e)) {
        if !found.contains(&gpu) {
            found.push(gpu);
        }
    }
    found
}

/// The cards of the encoders the sender lists, one a line.
pub fn read(lines: &[String]) -> Vec<Gpu> {
    cards(lines)
}

/// The card to code videos with instead of `stopped`, whose encoder
/// stopped the sender: the first other card that encodes here, by its place
/// in `found`.
pub fn instead_of(found: &[Gpu], stopped: &Gpu) -> Option<usize> {
    found.iter().position(|g| g != stopped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_whose_encoder_stopped_the_sender_gives_way_to_another() {
        let found = cards(&[
            "Intel® Quick Sync Video H.264 Encoder MFT".to_owned(),
            "NVIDIA H.264 Encoder MFT".to_owned(),
        ]);
        let intel = card("Intel® Hardware H265 Encoder MFT");
        assert_eq!(instead_of(&found, &intel), Some(1));
        // A computer with one card has none to give way to.
        assert_eq!(instead_of(&found[..1], &intel), None);
    }

    #[test]
    fn encoders_are_grouped_by_card() {
        let windows = [
            "Intel® Quick Sync Video H.264 Encoder MFT".to_owned(),
            "NVIDIA H.264 Encoder MFT".to_owned(),
        ];
        let labels: Vec<String> = cards(&windows).into_iter().map(|g| g.label).collect();
        assert_eq!(labels, ["Intel", "NVIDIA"]);
        let linux = [
            "vah264enc".to_owned(),
            "vah264lpenc".to_owned(),
            "nvcudah264enc".to_owned(),
            "nvh264enc".to_owned(),
        ];
        let values: Vec<String> = cards(&linux).into_iter().map(|g| g.value).collect();
        assert_eq!(values, ["va", "nv"]);
    }
}
