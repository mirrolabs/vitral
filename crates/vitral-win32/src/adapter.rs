// SPDX-License-Identifier: AGPL-3.0-only
//! The graphics card a program draws and captures with when it names none:
//! the first the system lists to it, which follows the program's graphics
//! preference (Settings, System, Display, Graphics); the card that shows
//! the desktop, whatever that preference; and every card, for the choice of
//! the one that draws the virtual displays ([`crate::render_card`]).

use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
};

use crate::display_protocol::ADAPTER_NAME;
use crate::render_card::Card;

/// The name of this program's first graphics card, as the system describes
/// it (`Intel(R) UHD Graphics`), or `None` if it has none but the
/// processor's software renderer.
pub fn first() -> Option<String> {
    // SAFETY: makes a DXGI factory; no parameters.
    let factory = unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }.ok()?;
    // SAFETY: asks for the first adapter; fails if there is none.
    let adapter = unsafe { factory.EnumAdapters1(0) }.ok()?;
    name(&adapter)
}

/// The name of the first graphics card with a monitor of its own: the one
/// that shows the desktop. On a laptop with two cards, the dedicated one
/// often has no monitor and is listed first to a program that prefers it;
/// `None` if no card has a monitor.
pub fn showing() -> Option<String> {
    // SAFETY: makes a DXGI factory; no parameters.
    let factory = unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }.ok()?;
    for index in 0.. {
        // SAFETY: asks for one adapter by index; past the last it fails.
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else {
            break;
        };
        // SAFETY: asks the adapter for its first output; fails if it has
        // none.
        if unsafe { adapter.EnumOutputs(0) }.is_ok() {
            if let Some(name) = name(&adapter) {
                return Some(name);
            }
        }
    }
    None
}

/// The graphics cards, in the order the system lists them to this program,
/// once each and without the processor's software renderer: the first is
/// the one a Direct3D device made without naming a card goes to, as the
/// screen capture's does. Their encoders are left empty
/// ([`crate::video::encoders_of`] lists them).
pub fn cards() -> Vec<Card> {
    // SAFETY: makes a DXGI factory; no parameters.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return Vec::new();
    };
    let mut found: Vec<Card> = Vec::new();
    for index in 0.. {
        // SAFETY: asks for one adapter by index; past the last it fails.
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else {
            break;
        };
        let Some(name) = name(&adapter) else {
            continue;
        };
        // SAFETY: reads the adapter's description into a value.
        let Ok(description) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        let luid = (
            description.AdapterLuid.LowPart,
            description.AdapterLuid.HighPart,
        );
        if found.iter().any(|c| c.luid == luid) {
            continue;
        }
        let shows = shows_own_monitor(&adapter);
        found.push(Card {
            luid,
            name,
            shows,
            encoders: Vec::new(),
        });
    }
    found
}

/// True if `adapter` has a monitor that is not one of Vitral's displays,
/// which are the outputs of the card that draws them.
fn shows_own_monitor(adapter: &IDXGIAdapter1) -> bool {
    for index in 0.. {
        // SAFETY: asks the adapter for one output by index; past the last
        // it fails.
        let Ok(output) = (unsafe { adapter.EnumOutputs(index) }) else {
            return false;
        };
        // SAFETY: reads the output's description into a value.
        let Ok(description) = (unsafe { output.GetDesc() }) else {
            continue;
        };
        let name = &description.DeviceName;
        let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
        let device = String::from_utf16_lossy(&name[..end]);
        let ours = crate::display::adapter_of(&device)
            .is_some_and(|a| a.eq_ignore_ascii_case(ADAPTER_NAME));
        if !ours {
            return true;
        }
    }
    false
}

/// The adapter's name, or `None` for the software renderer.
fn name(adapter: &IDXGIAdapter1) -> Option<String> {
    // SAFETY: reads the adapter's description into a value.
    let description = unsafe { adapter.GetDesc1() }.ok()?;
    if description.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
        return None;
    }
    let name = &description.Description;
    let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    let name = String::from_utf16_lossy(&name[..end]).trim().to_owned();
    (!name.is_empty()).then_some(name)
}
