// SPDX-License-Identifier: AGPL-3.0-only
//! What the page keeps in the browser's storage: this device's identity,
//! the computer its address names, and the computer's certificates, as it
//! names them during a session, kept with its address
//! ([`crate::address`]).

use js_sys::{Array, Uint8Array};
use vitral_transport::identity::Identity;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::Storage;

use super::SENDER_KEY;

const IDENTITY_KEY: &str = "vitral.identity";

/// Keeps the certificates the computer named, `args[0]` holding their
/// fingerprints one after another, with the address kept of it.
pub(super) fn certificates(args: &Array) {
    let Ok(flat) = args.get(0).dyn_into::<Uint8Array>() else {
        return;
    };
    let hashes: Vec<[u8; 32]> = flat
        .to_vec()
        .chunks_exact(32)
        .filter_map(|h| h.try_into().ok())
        .collect();
    let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
        return;
    };
    let Some(kept) = storage.get_item(SENDER_KEY).ok().flatten() else {
        return;
    };
    if let Some(updated) = crate::address::with_certificates(&kept, &hashes) {
        let _ = storage.set_item(SENDER_KEY, &updated);
    }
}

/// This device's identity, as text: the one kept in local storage, or a new
/// one, then kept.
pub(super) fn device_identity(storage: Option<&Storage>) -> Result<String, JsValue> {
    let saved = storage
        .and_then(|s| s.get_item(IDENTITY_KEY).ok().flatten())
        .filter(|t| Identity::from_text(t).is_some());
    if let Some(identity) = saved {
        return Ok(identity);
    }
    let identity = Identity::generate().map_err(|e| e.to_string())?.to_text();
    if let Some(s) = storage {
        let _ = s.set_item(IDENTITY_KEY, &identity);
    }
    Ok(identity)
}

/// The sender the page's address names (docs/browser-link.md), as the
/// fragment of the address: the one in the address, kept for the next
/// visit, or else the one kept from the last visit.
pub(super) fn sender_named(location: &web_sys::Location, storage: Option<&Storage>) -> String {
    let fragment = location.hash().unwrap_or_default();
    if crate::convert::sender_from_fragment(&fragment).is_some() {
        // With the certificates it named since ([`crate::address::merged`]).
        let kept = storage.and_then(|s| s.get_item(SENDER_KEY).ok().flatten());
        let fragment = crate::address::merged(&fragment, &kept.unwrap_or_default());
        if let Some(s) = storage {
            let _ = s.set_item(SENDER_KEY, &fragment);
        }
        return fragment;
    }
    storage
        .and_then(|s| s.get_item(SENDER_KEY).ok().flatten())
        .unwrap_or_default()
}
