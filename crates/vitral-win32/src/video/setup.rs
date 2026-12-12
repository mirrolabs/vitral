// SPDX-License-Identifier: AGPL-3.0-only
//! Finding the system's video encoders and setting one up: low latency, a
//! bit rate with a peak, the format's most common profile, NV12 in BT.709.

use std::ffi::c_void;
use std::sync::OnceLock;

use windows::core::{Interface, GUID, PWSTR};
use windows::Win32::Media::MediaFoundation::{
    eAVEncCommonRateControlMode_CBR, eAVEncCommonRateControlMode_PeakConstrainedVBR,
    CODECAPI_AVEncCommonBufferSize, CODECAPI_AVEncCommonMaxBitRate,
    CODECAPI_AVEncCommonMeanBitRate, CODECAPI_AVEncCommonQualityVsSpeed,
    CODECAPI_AVEncCommonRateControlMode, CODECAPI_AVEncMPVDefaultBPictureCount,
    CODECAPI_AVEncMPVGOPSize, CODECAPI_AVLowLatencyMode, ICodecAPI, IMFActivate, IMFAttributes,
    IMFMediaType, IMFTransform, MFCreateMediaType, MFMediaType_Video, MFNominalRange_16_235,
    MFStartup, MFT_FRIENDLY_NAME_Attribute, MFVideoFormat_NV12, MFVideoInterlace_Progressive,
    MFVideoPrimaries_BT709, MFVideoTransFunc_709, MFVideoTransferMatrix_BT709, MFSTARTUP_LITE,
    MF_LOW_LATENCY, MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE,
    MF_MT_MAJOR_TYPE, MF_MT_MPEG2_PROFILE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
    MF_MT_TRANSFER_FUNCTION, MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_VIDEO_PRIMARIES, MF_MT_YUV_MATRIX,
    MF_TRANSFORM_ASYNC, MF_TRANSFORM_ASYNC_UNLOCK, MF_VERSION,
};
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_MULTITHREADED};
use windows::Win32::System::Variant::VARIANT;

use super::Settings;
use crate::coded::Format;

type Result<T> = std::result::Result<T, String>;

fn failed(what: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |e| format!("{what}: {e}")
}

/// Joins this thread to COM's multithreaded apartment, once per thread;
/// Media Foundation's encoders and decoders are made and driven from such
/// threads.
pub(super) fn join_com() {
    thread_local! {
        static JOINED: () = {
            // SAFETY: no reserved pointer; joining twice is refused, not
            // harmful, and a thread already in another apartment keeps it.
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        };
    }
    JOINED.with(|_| ());
}

/// Starts Media Foundation once for the program, which then keeps it.
pub(super) fn start_media_foundation() -> bool {
    static STARTED: OnceLock<bool> = OnceLock::new();
    *STARTED.get_or_init(|| {
        join_com();
        // SAFETY: the version is the one these bindings were made for.
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) }.is_ok()
    })
}

/// The system's hardware encoders of `format`, the preferred first, each
/// made for its own graphics card; then, if `software`, the system's own
/// encoders of it that run on the processor.
pub(super) fn encoders(format: Format, software: bool) -> Vec<IMFActivate> {
    if !start_media_foundation() {
        return Vec::new();
    }
    join_com();
    let mut found = super::cards::encoders(format);
    if software {
        let names: Vec<String> = found.iter().map(name).collect();
        found.extend(
            super::cards::software(format)
                .into_iter()
                .filter(|a| !names.contains(&name(a))),
        );
    }
    found
}

/// The encoder's name, for logs.
pub(super) fn name(activate: &IMFActivate) -> String {
    let mut text = PWSTR::null();
    let mut length = 0u32;
    // SAFETY: both out-pointers are valid locals; on success the string is
    // the caller's to free.
    let read = unsafe {
        activate.GetAllocatedString(&MFT_FRIENDLY_NAME_Attribute, &mut text, &mut length)
    };
    if read.is_err() || text.is_null() {
        return String::from("a video encoder");
    }
    // SAFETY: the call returned a string of `length` characters at `text`.
    let name = unsafe { text.to_string() }.unwrap_or_default();
    // SAFETY: the string came from the call, allocated with the COM
    // allocator, and is freed once.
    unsafe { CoTaskMemFree(Some(text.0 as *const c_void)) };
    name
}

/// An encoder set up for `settings`, and whether it works asynchronously.
pub(super) fn open(activate: &IMFActivate, settings: &Settings) -> Result<(IMFTransform, bool)> {
    // SAFETY: the activation object came from MFTEnumEx.
    let transform: IMFTransform =
        unsafe { activate.ActivateObject() }.map_err(failed("starting the encoder"))?;
    // SAFETY: asks the encoder for its attribute store.
    let attributes = unsafe { transform.GetAttributes() }.ok();
    let is_async = attributes.as_ref().is_some_and(|a| {
        // SAFETY: reads one value of the encoder's attribute store.
        unsafe { a.GetUINT32(&MF_TRANSFORM_ASYNC) }.is_ok_and(|v| v == 1)
    });
    if let Some(attributes) = &attributes {
        if is_async {
            // SAFETY: sets one value of the encoder's attribute store; an
            // asynchronous encoder works only once unlocked.
            unsafe { attributes.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1) }
                .map_err(failed("unlocking the encoder"))?;
        }
        // SAFETY: as above; an encoder that does not know it ignores it.
        let _ = unsafe { attributes.SetUINT32(&MF_LOW_LATENCY, 1) };
    }
    if let Ok(codec) = transform.cast::<ICodecAPI>() {
        configure(&codec, settings);
    }
    let format = settings.format;
    let output = media_type(settings, super::format::subtype(format))?;
    set(&output, &MF_MT_AVG_BITRATE, settings.bitrate)?;
    set(
        &output,
        &MF_MT_MPEG2_PROFILE,
        super::format::profile(format),
    )?;
    // SAFETY: the type is a complete output type of the format for stream 0.
    unsafe { transform.SetOutputType(0, &output, 0) }
        .map_err(|e| format!("the {} output: {e}", format.name()))?;
    let input = media_type(settings, MFVideoFormat_NV12)?;
    // SAFETY: the type is a complete NV12 input type for stream 0.
    unsafe { transform.SetInputType(0, &input, 0) }.map_err(failed("the NV12 input"))?;
    // Re-apply low-latency and speed settings after input/output types are set:
    // NVIDIA and Intel MFTs initialize their internal encoder session on
    // SetInputType and can reset ICodecAPI values applied before negotiation.
    if let Ok(codec) = transform.cast::<ICodecAPI>() {
        configure(&codec, settings);
    }
    Ok((transform, is_async))
}

/// Low latency, a bit rate that may rise to [`PEAK_PERCENT`] of its mean
/// for a moment (constant where the encoder takes no other), and a key
/// frame only when asked (or once an hour): a key frame of the whole screen
/// is many times larger than the pictures around it, and would hold the
/// link up; no picture that waits for a later one (B frames);
/// a rate buffer of a few pictures (six by default, from `vitral-video`),
/// room for a picture that changes much of the screen without holding the
/// link up long; and pictures that make the most of their bits
/// ([`QUALITY_VS_SPEED`]). An encoder that refuses
/// one keeps its own.
/// From 0, the fastest encoding, to 100, the best pictures for their bits:
/// a picture's coding time holds the sender, and what moves goes exact
/// again once still, so speed comes first. At 40, a laptop's encoder took
/// 15 to 17 ms for a picture of 2340 by 1080, and menus went at 20 to 30
/// pictures a second.
const QUALITY_VS_SPEED: u32 = 0;

/// How far above its mean the bit rate may rise, in percent: a picture
/// where much changes at once, a menu opening, gets the bits to be sharp
/// at once, and one where little changes takes few, rather than a constant
/// rate that starves the one and pads the other.
const PEAK_PERCENT: u64 = 125;

fn configure(codec: &ICodecAPI, settings: &Settings) {
    let picture_bits = settings.bitrate / settings.fps.max(1);
    let peak = (u64::from(settings.bitrate) * PEAK_PERCENT / 100).min(u64::from(u32::MAX)) as u32;
    // A peak-constrained variable rate, or a constant one where the encoder
    // refuses it.
    let variable = VARIANT::from(eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32);
    // SAFETY: both pointers are to valid locals for the call's length.
    if unsafe { codec.SetValue(&CODECAPI_AVEncCommonRateControlMode, &variable) }.is_err() {
        let constant = VARIANT::from(eAVEncCommonRateControlMode_CBR.0 as u32);
        // SAFETY: as above.
        let _ = unsafe { codec.SetValue(&CODECAPI_AVEncCommonRateControlMode, &constant) };
    }
    let values: [(GUID, VARIANT); 7] = [
        (CODECAPI_AVLowLatencyMode, VARIANT::from(true)),
        (
            CODECAPI_AVEncCommonQualityVsSpeed,
            VARIANT::from(QUALITY_VS_SPEED),
        ),
        (
            CODECAPI_AVEncCommonMeanBitRate,
            VARIANT::from(settings.bitrate),
        ),
        (CODECAPI_AVEncCommonMaxBitRate, VARIANT::from(peak)),
        (
            CODECAPI_AVEncMPVGOPSize,
            VARIANT::from(settings.fps.max(1).saturating_mul(3600)),
        ),
        (CODECAPI_AVEncMPVDefaultBPictureCount, VARIANT::from(0u32)),
        (
            CODECAPI_AVEncCommonBufferSize,
            VARIANT::from(picture_bits.saturating_mul(settings.buffer_pictures.max(1))),
        ),
    ];
    for (api, value) in values {
        // SAFETY: both pointers are to valid locals for the call's length.
        let _ = unsafe { codec.SetValue(&api, &value) };
    }
}

/// Sets the mean bit rate of a running encoder, and its peak.
pub(super) fn set_bitrate(codec: &ICodecAPI, bitrate: u32) -> Result<()> {
    let peak = (u64::from(bitrate) * PEAK_PERCENT / 100).min(u64::from(u32::MAX)) as u32;
    // SAFETY: both pointers are to valid locals for the call's length.
    unsafe { codec.SetValue(&CODECAPI_AVEncCommonMeanBitRate, &VARIANT::from(bitrate)) }
        .map_err(failed("the bit rate"))?;
    // SAFETY: as above; an encoder with no peak keeps its mean.
    let _ = unsafe { codec.SetValue(&CODECAPI_AVEncCommonMaxBitRate, &VARIANT::from(peak)) };
    Ok(())
}

/// A progressive video type of `subtype` with the picture's size and rate.
fn media_type(settings: &Settings, subtype: GUID) -> Result<IMFMediaType> {
    // SAFETY: makes an empty media type.
    let media = unsafe { MFCreateMediaType() }.map_err(failed("a media type"))?;
    guid(&media, &MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    guid(&media, &MF_MT_SUBTYPE, &subtype)?;
    let size = (u64::from(settings.width) << 32) | u64::from(settings.height);
    let rate = (u64::from(settings.fps.max(1)) << 32) | 1;
    for (key, value) in [
        (MF_MT_FRAME_SIZE, size),
        (MF_MT_FRAME_RATE, rate),
        (MF_MT_PIXEL_ASPECT_RATIO, (1 << 32) | 1),
    ] {
        // SAFETY: sets one value of the media type.
        unsafe { media.SetUINT64(&key, value) }.map_err(failed("a media type"))?;
    }
    set(
        &media,
        &MF_MT_INTERLACE_MODE,
        MFVideoInterlace_Progressive.0 as u32,
    )?;
    // BT.709 in limited range, as `nv12` converts the pictures, said in the
    // stream: the receiver turns them back into the same colours, and a
    // picture shown as video matches the exact one around it.
    for (key, value) in [
        (MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0),
        (MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0),
        (MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0),
        (MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0),
    ] {
        set(&media, &key, value as u32)?;
    }
    Ok(media)
}

fn set(attributes: &IMFAttributes, key: &GUID, value: u32) -> Result<()> {
    // SAFETY: sets one value of the attribute store.
    unsafe { attributes.SetUINT32(key, value) }.map_err(failed("a media type"))
}

fn guid(attributes: &IMFAttributes, key: &GUID, value: &GUID) -> Result<()> {
    // SAFETY: sets one value of the attribute store.
    unsafe { attributes.SetGUID(key, value) }.map_err(failed("a media type"))
}
