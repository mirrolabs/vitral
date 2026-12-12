// SPDX-License-Identifier: AGPL-3.0-only
//! What Media Foundation calls each coded format.

use windows::core::GUID;
use windows::Win32::Media::MediaFoundation::{
    eAVEncAV1VProfile_Main_420_8, eAVEncH264VProfile_Base, eAVEncH265VProfile_Main_420_8,
    MFVideoFormat_AV1, MFVideoFormat_H264, MFVideoFormat_HEVC,
};

use crate::coded::Format;

/// Media Foundation's subtype for it.
pub(super) fn subtype(format: Format) -> GUID {
    match format {
        Format::H264 => MFVideoFormat_H264,
        Format::Hevc => MFVideoFormat_HEVC,
        Format::Av1 => MFVideoFormat_AV1,
    }
}

/// The profile asked for: the one every decoder of the format takes.
pub(super) fn profile(format: Format) -> u32 {
    match format {
        Format::H264 => eAVEncH264VProfile_Base.0 as u32,
        Format::Hevc => eAVEncH265VProfile_Main_420_8.0 as u32,
        Format::Av1 => eAVEncAV1VProfile_Main_420_8.0 as u32,
    }
}
