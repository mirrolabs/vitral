// SPDX-License-Identifier: AGPL-3.0-only
//! How smooth the screen is on the devices: the share of its changes that
//! reached them, shown instead of frames a second, which read low on a calm
//! screen and were taken for slowness.

/// The share of the screen's `changed` pictures that `sent` frames carried,
/// as a whole percent: all of them on a still screen. Video frames may
/// outnumber the changes, which is no more than all.
pub fn percent(sent: f32, changed: Option<f32>) -> Option<String> {
    let changed = changed?;
    let share = if changed <= 0.0 {
        1.0
    } else {
        (sent / changed).min(1.0)
    };
    Some(format!("{:.0}", share * 100.0))
}

#[cfg(test)]
mod tests {
    use super::percent;

    #[test]
    fn smoothness_is_the_share_of_changes_sent() {
        assert_eq!(percent(17.0, Some(17.0)).as_deref(), Some("100"));
        assert_eq!(percent(19.0, Some(31.0)).as_deref(), Some("61"));
        assert_eq!(percent(0.0, Some(0.0)).as_deref(), Some("100"));
        assert_eq!(percent(62.0, Some(28.0)).as_deref(), Some("100"));
        assert_eq!(percent(30.0, None), None);
    }
}
