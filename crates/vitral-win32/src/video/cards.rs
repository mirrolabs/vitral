// SPDX-License-Identifier: AGPL-3.0-only
//! The system's hardware video encoders, listed for each graphics card.
//!
//! An encoder listed for the system as a whole is made for the card that
//! shows the desktop: on a laptop with two cards, the other card's encoder
//! then cannot start. So each card's encoders are listed with that card
//! named (its LUID, through `MFTEnum2`), and each starts on its own card.
//! The cards come in the system's order, the one that shows the desktop
//! first; encoders listed for the system as a whole and for no card follow.

use std::ffi::c_void;
use std::ptr::null_mut;

use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
};
use windows::Win32::Media::MediaFoundation::{
    IMFActivate, IMFAttributes, MFCreateAttributes, MFMediaType_Video, MFTEnum2, MFTEnumEx,
    MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_ADAPTER_LUID, MFT_ENUM_FLAG, MFT_ENUM_FLAG_HARDWARE,
    MFT_ENUM_FLAG_SORTANDFILTER, MFT_ENUM_FLAG_SYNCMFT, MFT_REGISTER_TYPE_INFO,
};
use windows::Win32::System::Com::CoTaskMemFree;

use crate::coded::Format;

const FLAGS: MFT_ENUM_FLAG =
    MFT_ENUM_FLAG(MFT_ENUM_FLAG_HARDWARE.0 | MFT_ENUM_FLAG_SORTANDFILTER.0);
/// The system's software encoders, which run on the processor.
const SOFTWARE: MFT_ENUM_FLAG =
    MFT_ENUM_FLAG(MFT_ENUM_FLAG_SYNCMFT.0 | MFT_ENUM_FLAG_SORTANDFILTER.0);

fn output(format: Format) -> MFT_REGISTER_TYPE_INFO {
    MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: super::format::subtype(format),
    }
}

/// The hardware encoders of `format` of every card, the preferred first; then
/// any listed for the system as a whole and for no card (a card the system
/// does not name, or a driver that does not list its encoders by card), so
/// that none is lost.
pub(super) fn encoders(format: Format) -> Vec<IMFActivate> {
    let info = output(format);
    let mut found: Vec<IMFActivate> = cards().iter().flat_map(|c| for_card(c, &info)).collect();
    let names: Vec<String> = found.iter().map(super::setup::name).collect();
    found.extend(
        for_system(&info, FLAGS)
            .into_iter()
            .filter(|a| !names.contains(&super::setup::name(a))),
    );
    found
}

/// The names of the hardware encoders of the card `luid` (a LUID's low and
/// high parts), of every format, once each.
pub fn encoders_of(luid: (u32, i32)) -> Vec<String> {
    if !super::setup::start_media_foundation() {
        return Vec::new();
    }
    super::setup::join_com();
    let luid = LUID {
        LowPart: luid.0,
        HighPart: luid.1,
    };
    let mut names: Vec<String> = Vec::new();
    for format in [Format::Av1, Format::Hevc, Format::H264] {
        for name in for_card(&luid, &output(format))
            .iter()
            .map(super::setup::name)
        {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

/// The system's software encoders of `format`, the preferred first.
pub(super) fn software(format: Format) -> Vec<IMFActivate> {
    for_system(&output(format), SOFTWARE)
}

/// The graphics cards, by LUID: those with a monitor of their own first,
/// then the others, each in the system's order; not the processor's
/// software renderer. Where no encoder is named, the card that shows the
/// desktop codes the pictures fastest: on a laptop, the dedicated card,
/// listed first to a program that prefers it, took 15 to 17 ms a picture
/// against 6 to 8 for the built-in one, each picture crossing to it and the
/// card waking for it. The application names the dedicated card's encoder
/// where it asks for that card ([`crate::render_card`]: that card then also
/// draws and records the virtual displays).
fn cards() -> Vec<LUID> {
    // SAFETY: makes a DXGI factory; no parameters.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return Vec::new();
    };
    let mut found: Vec<(bool, LUID)> = Vec::new();
    for index in 0.. {
        // SAFETY: asks for one adapter by index; past the last it fails.
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else {
            break;
        };
        // SAFETY: reads the adapter's description into a value.
        let Ok(description) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        let software = description.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0;
        let luid = description.AdapterLuid;
        let seen = found
            .iter()
            .any(|(_, l)| (l.LowPart, l.HighPart) == (luid.LowPart, luid.HighPart));
        if !software && !seen {
            // SAFETY: asks the adapter for its first output; fails if it
            // has none.
            let shows = unsafe { adapter.EnumOutputs(0) }.is_ok();
            found.push((shows, luid));
        }
    }
    // A stable sort: those that show first, in the system's order.
    found.sort_by_key(|&(shows, _)| !shows);
    found.into_iter().map(|(_, luid)| luid).collect()
}

/// The encoders made for the card `luid`.
fn for_card(luid: &LUID, info: &MFT_REGISTER_TYPE_INFO) -> Vec<IMFActivate> {
    let mut attributes: Option<IMFAttributes> = None;
    // SAFETY: the out-pointer is a valid local.
    if unsafe { MFCreateAttributes(&mut attributes, 1) }.is_err() {
        return Vec::new();
    }
    let Some(attributes) = attributes else {
        return Vec::new();
    };
    let mut blob = luid.LowPart.to_le_bytes().to_vec();
    blob.extend_from_slice(&luid.HighPart.to_le_bytes());
    // SAFETY: sets one value of the attribute store from a valid slice.
    if unsafe { attributes.SetBlob(&MFT_ENUM_ADAPTER_LUID, &blob) }.is_err() {
        return Vec::new();
    }
    let mut list: *mut Option<IMFActivate> = null_mut();
    let mut count = 0u32;
    // SAFETY: the output type, the attribute store and both out-pointers
    // are valid for the call, which fills `list` with `count` entries that
    // the caller then owns.
    let found = unsafe {
        MFTEnum2(
            MFT_CATEGORY_VIDEO_ENCODER,
            FLAGS,
            None,
            Some(info),
            &attributes,
            &mut list,
            &mut count,
        )
    };
    if found.is_err() {
        return Vec::new();
    }
    take(list, count)
}

/// The encoders listed for the system as a whole, by `flags`.
fn for_system(info: &MFT_REGISTER_TYPE_INFO, flags: MFT_ENUM_FLAG) -> Vec<IMFActivate> {
    let mut list: *mut Option<IMFActivate> = null_mut();
    let mut count = 0u32;
    // SAFETY: the output type and both out-pointers are valid locals; the
    // call fills `list` with `count` entries that the caller then owns.
    let found = unsafe {
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            flags,
            None,
            Some(info),
            &mut list,
            &mut count,
        )
    };
    if found.is_err() {
        return Vec::new();
    }
    take(list, count)
}

/// Moves the entries out of an array the system allocated, and frees it.
pub(super) fn take(list: *mut Option<IMFActivate>, count: u32) -> Vec<IMFActivate> {
    if list.is_null() {
        return Vec::new();
    }
    // SAFETY: the enumeration returned `count` initialized entries at `list`.
    let entries = unsafe { std::slice::from_raw_parts_mut(list, count as usize) };
    let encoders = entries.iter_mut().filter_map(Option::take).collect();
    // SAFETY: the array came from the enumeration, which allocates it with
    // the COM allocator; its entries were all moved out above.
    unsafe { CoTaskMemFree(Some(list as *const c_void)) };
    encoders
}
