// SPDX-License-Identifier: AGPL-3.0-only
//! The page's options in its address that leave features out:
//! `?without=layer-copy,tiles` offers the sender every feature but those, by
//! the names the logs give them ([`vitral_proto::caps::names`]). To tell
//! which feature a picture that goes wrong on some device comes from.

use vitral_proto::caps;

/// The feature bits named in `search`, a page address's query
/// (`?without=a,b`); names that are not features are left out.
pub fn without_in(search: &str) -> u32 {
    named_in(search, caps::ALL, caps::names)
}

/// The same of the second word of features ([`caps::more`]).
pub fn without_more_in(search: &str) -> u32 {
    named_in(search, caps::more::ALL, caps::more::names)
}

/// The bits of `all` that `names` calls as `search` names them.
fn named_in(search: &str, all: u32, names: fn(u32) -> Vec<&'static str>) -> u32 {
    let query = search.strip_prefix('?').unwrap_or(search);
    let Some(list) = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("without="))
    else {
        return 0;
    };
    list.split([',', '+', ' '])
        .flat_map(|name| (0..32).map(move |bit| (name, 1u32 << bit)))
        .filter(|&(name, bit)| all & bit != 0 && names(bit) == [name])
        .fold(0, |bits, (_, bit)| bits | bit)
}

/// Explicit maximum screen side requested via `?max=N` (in physical pixels),
/// clamped to `640..=3840` so TV or tablet users can override the default cap.
pub fn max_side_in(search: &str) -> Option<f64> {
    let query = search.strip_prefix('?').unwrap_or(search);
    let raw = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("max="))?;
    let px: f64 = raw.parse().ok()?;
    (px.is_finite() && px > 0.0).then(|| px.clamp(640.0, 3840.0))
}

/// True if `search`, a page address's query, says `film=off`: a playing
/// video is then shown as it arrives, with no playout buffer
/// ([`crate::film`]). To compare both on one link.
pub fn film_off_in(search: &str) -> bool {
    let query = search.strip_prefix('?').unwrap_or(search);
    query.split('&').any(|pair| pair == "film=off")
}

/// True if this page's address says `film=off` ([`film_off_in`]).
#[cfg(target_arch = "wasm32")]
pub fn film_off() -> bool {
    film_off_in(&search())
}

/// This page's address's query.
#[cfg(target_arch = "wasm32")]
fn search() -> String {
    js_sys::Reflect::get(&js_sys::global(), &"location".into())
        .and_then(|location| js_sys::Reflect::get(&location, &"search".into()))
        .ok()
        .and_then(|search| search.as_string())
        .unwrap_or_default()
}

/// The features this page's address leaves out.
#[cfg(target_arch = "wasm32")]
pub fn without() -> u32 {
    without_in(&search())
}

/// The same of the second word.
#[cfg(target_arch = "wasm32")]
pub fn without_more() -> u32 {
    without_more_in(&search())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_features_are_left_out() {
        assert_eq!(without_in(""), 0);
        assert_eq!(without_in("?video=off"), 0);
        assert_eq!(without_in("?without=layer-copy"), caps::LAYER_COPY);
        assert_eq!(
            without_in("?video=off&without=tiles,layer-copy"),
            caps::TILES | caps::LAYER_COPY
        );
        assert_eq!(without_in("?without=blend+zstd"), caps::BLEND | caps::ZSTD);
        assert_eq!(without_in("?without=nothing,tiles"), caps::TILES);
        assert_eq!(without_more_in("?without=pen,tiles"), caps::more::PEN);
        assert_eq!(without_in("?without=pen"), 0, "of the second word");
        assert_eq!(without_more_in("?without=more"), 0);
        assert_eq!(max_side_in(""), None);
        assert_eq!(max_side_in("?max=1920"), Some(1920.0));
        assert_eq!(max_side_in("?video=h264&max=3840"), Some(3840.0));
        assert_eq!(max_side_in("?max=99999"), Some(3840.0));
        assert_eq!(max_side_in("?max=100"), Some(640.0));
        assert_eq!(max_side_in("?max=abc"), None);
        assert!(film_off_in("?renderer=webgl&film=off"));
        assert!(!film_off_in("?film=on") && !film_off_in(""));
    }
}
