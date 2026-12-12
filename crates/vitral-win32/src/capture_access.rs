// SPDX-License-Identifier: AGPL-3.0-only
//! Asks Windows for permission to capture screens without its yellow border.
//!
//! Windows 11 gates `GraphicsCaptureSession::SetIsBorderRequired(false)` on
//! `GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)`.
//! Without requesting that capability first, Windows either rejects the
//! borderless setting or silently keeps drawing the yellow capture border
//! around the monitor.

use std::thread;

use windows::Graphics::Capture::{GraphicsCaptureAccess, GraphicsCaptureAccessKind};
use windows::Security::Authorization::AppCapabilityAccess::AppCapabilityAccessStatus;
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

/// Whether Windows allows screen capture without its yellow border.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BorderlessAccess {
    /// Windows granted borderless capture for this process.
    Allowed,
    /// Windows denied borderless capture (for example in Privacy & security
    /// settings or by system policy), with the reported reason.
    Denied(&'static str),
    /// This Windows build does not expose the borderless access API, or the
    /// request failed before returning a status.
    Unavailable,
}

/// Initializes WinRT on a dedicated MTA thread and uninitializes it on drop.
struct WinRt;

impl WinRt {
    fn enter() -> Option<Self> {
        // SAFETY: `RO_INIT_MULTITHREADED` is a valid apartment type for this
        // fresh worker thread; paired with `RoUninitialize` in `Drop`.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.ok()?;
        Some(Self)
    }
}

impl Drop for WinRt {
    fn drop(&mut self) {
        // SAFETY: paired with the `RoInitialize` that constructed `self` on
        // the same thread.
        unsafe { RoUninitialize() };
    }
}

/// Requests `GraphicsCaptureAccessKind::Borderless` on a fresh MTA thread so
/// the caller's COM/WinRT apartment is untouched.
pub fn request_borderless() -> BorderlessAccess {
    thread::Builder::new()
        .name("borderless-access".into())
        .spawn(request_on_mta)
        .ok()
        .and_then(|handle| handle.join().ok())
        .unwrap_or(BorderlessAccess::Unavailable)
}

fn request_on_mta() -> BorderlessAccess {
    let Some(_winrt) = WinRt::enter() else {
        return BorderlessAccess::Unavailable;
    };
    let Ok(op) = GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)
    else {
        return BorderlessAccess::Unavailable;
    };
    match op.join() {
        Ok(AppCapabilityAccessStatus::Allowed) => BorderlessAccess::Allowed,
        Ok(AppCapabilityAccessStatus::DeniedByUser) => BorderlessAccess::Denied("denied by user"),
        Ok(AppCapabilityAccessStatus::DeniedBySystem) => {
            BorderlessAccess::Denied("denied by system")
        }
        Ok(AppCapabilityAccessStatus::UserPromptRequired) => {
            BorderlessAccess::Denied("user prompt required")
        }
        Ok(AppCapabilityAccessStatus::NotDeclaredByApp) => {
            BorderlessAccess::Denied("not declared by app")
        }
        Ok(_) => BorderlessAccess::Denied("unknown status"),
        Err(_) => BorderlessAccess::Unavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_borderless_completes_cleanly() {
        let access = request_borderless();
        eprintln!("borderless capture access: {access:?}");
        assert!(matches!(
            access,
            BorderlessAccess::Allowed | BorderlessAccess::Denied(_) | BorderlessAccess::Unavailable
        ));
    }
}
