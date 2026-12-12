// SPDX-License-Identifier: AGPL-3.0-only
//! Finding the system's video decoders and setting one up: the coded stream
//! in, NV12 out, with low latency.

use std::ptr::null_mut;

use windows::core::{Interface, GUID};
use windows::Win32::Media::MediaFoundation::{
    CODECAPI_AVLowLatencyMode, ICodecAPI, IMFActivate, IMFMediaType, IMFTransform,
    MFCreateMediaType, MFMediaType_Video, MFTEnumEx, MFVideoFormat_AV1, MFVideoFormat_H264,
    MFVideoFormat_HEVC, MFVideoFormat_NV12, MFVideoFormat_VP90, MFVideoInterlace_Progressive,
    MFT_CATEGORY_VIDEO_DECODER, MFT_ENUM_FLAG, MFT_ENUM_FLAG_SORTANDFILTER, MFT_ENUM_FLAG_SYNCMFT,
    MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
    MFT_REGISTER_TYPE_INFO, MF_LOW_LATENCY, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE,
    MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
    MF_TRANSFORM_ASYNC,
};
use windows::Win32::System::Variant::VARIANT;

use super::Coding;
use crate::video::{cards, setup};

type Result<T> = std::result::Result<T, String>;

fn failed(what: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |e| format!("{what}: {e}")
}

/// The decoders that work synchronously: those that come with Windows, or
/// with its extensions for HEVC, AV1 and VP9, which decode on the processor
/// when given no graphics device. Hardware decoders, which all work
/// asynchronously, are not listed.
const FLAGS: MFT_ENUM_FLAG = MFT_ENUM_FLAG(MFT_ENUM_FLAG_SYNCMFT.0 | MFT_ENUM_FLAG_SORTANDFILTER.0);

/// Media Foundation's subtype for the coded stream.
fn subtype(coding: Coding) -> GUID {
    match coding {
        Coding::H264 => MFVideoFormat_H264,
        Coding::Hevc => MFVideoFormat_HEVC,
        Coding::Av1 => MFVideoFormat_AV1,
        Coding::Vp9 => MFVideoFormat_VP90,
    }
}

/// The system's decoders of `coding`, the preferred first.
pub(super) fn decoders(coding: Coding) -> Vec<IMFActivate> {
    if !setup::start_media_foundation() {
        return Vec::new();
    }
    setup::join_com();
    let input = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: subtype(coding),
    };
    let mut list: *mut Option<IMFActivate> = null_mut();
    let mut count = 0u32;
    // SAFETY: the input type and both out-pointers are valid locals; the
    // call fills `list` with `count` entries that the caller then owns.
    let found = unsafe {
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_DECODER,
            FLAGS,
            Some(&input),
            None,
            &mut list,
            &mut count,
        )
    };
    if found.is_err() {
        return Vec::new();
    }
    cards::take(list, count)
}

/// Releases what activating a decoder made.
pub(super) fn shut(activate: &IMFActivate) {
    // SAFETY: the activation object came from MFTEnumEx; once shut down, the
    // decoder it made is not used again.
    let _ = unsafe { activate.ShutdownObject() };
}

/// A decoder of `coding` for pictures of `width` by `height`, its input
/// type set; asked for low latency, a picture out for each picture in.
pub(super) fn open(
    activate: &IMFActivate,
    coding: Coding,
    width: u32,
    height: u32,
) -> Result<IMFTransform> {
    // SAFETY: the activation object came from MFTEnumEx.
    let transform: IMFTransform =
        unsafe { activate.ActivateObject() }.map_err(failed("starting the decoder"))?;
    // SAFETY: asks the decoder for its attribute store.
    if let Ok(attributes) = unsafe { transform.GetAttributes() } {
        // SAFETY: reads one value of the decoder's attribute store.
        if unsafe { attributes.GetUINT32(&MF_TRANSFORM_ASYNC) }.is_ok_and(|v| v == 1) {
            return Err(String::from("it works asynchronously"));
        }
        // SAFETY: sets one value of the attribute store; a decoder that does
        // not know it ignores it.
        let _ = unsafe { attributes.SetUINT32(&MF_LOW_LATENCY, 1) };
    }
    if let Ok(codec) = transform.cast::<ICodecAPI>() {
        // SAFETY: both pointers are to valid values for the call. Without
        // it, Windows' H.264 decoder holds pictures back to reorder them.
        let _ = unsafe { codec.SetValue(&CODECAPI_AVLowLatencyMode, &VARIANT::from(true)) };
    }
    let input = input_type(coding, width, height)?;
    // SAFETY: the type is a complete input type of the stream for stream 0.
    unsafe { transform.SetInputType(0, &input, 0) }
        .map_err(|e| format!("the {} input: {e}", coding.name()))?;
    Ok(transform)
}

/// The coded stream's type: its subtype, size and progressive pictures.
fn input_type(coding: Coding, width: u32, height: u32) -> Result<IMFMediaType> {
    let failed = failed("a media type");
    // SAFETY: makes an empty media type.
    let media = unsafe { MFCreateMediaType() }.map_err(&failed)?;
    // SAFETY: sets one value of the media type.
    unsafe { media.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video) }.map_err(&failed)?;
    // SAFETY: as above.
    unsafe { media.SetGUID(&MF_MT_SUBTYPE, &subtype(coding)) }.map_err(&failed)?;
    let size = (u64::from(width) << 32) | u64::from(height);
    // SAFETY: as above.
    unsafe { media.SetUINT64(&MF_MT_FRAME_SIZE, size) }.map_err(&failed)?;
    // SAFETY: as above.
    unsafe { media.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1 << 32) | 1) }.map_err(&failed)?;
    let progressive = MFVideoInterlace_Progressive.0 as u32;
    // SAFETY: as above.
    unsafe { media.SetUINT32(&MF_MT_INTERLACE_MODE, progressive) }.map_err(&failed)?;
    Ok(media)
}

/// How the decoder lays out its pictures, and the space one needs.
#[derive(Debug, Clone, Copy)]
pub(super) struct Layout {
    /// The coded size, which may be larger than the picture's.
    pub width: usize,
    pub height: usize,
    /// Bytes from one row to the next, where the type says it.
    pub stride: Option<usize>,
    /// Space for one picture; `None` where the decoder provides it.
    pub space: Option<usize>,
}

/// Takes the first NV12 output the decoder offers, at the coded size it now
/// says: after the input type is set, and again whenever the stream
/// changes. `width` by `height` stands for a size the decoder does not say.
pub(super) fn choose_output(transform: &IMFTransform, width: u32, height: u32) -> Result<Layout> {
    for index in 0u32.. {
        // SAFETY: asks for one output type offered on stream 0; past the
        // last, the call fails.
        let Ok(offered) = (unsafe { transform.GetOutputAvailableType(0, index) }) else {
            break;
        };
        // SAFETY: reads one value of the offered type.
        if unsafe { offered.GetGUID(&MF_MT_SUBTYPE) }.is_ok_and(|s| s == MFVideoFormat_NV12) {
            // SAFETY: sets a type the decoder itself offered.
            unsafe { transform.SetOutputType(0, &offered, 0) }
                .map_err(failed("the NV12 output"))?;
            return layout(transform, &offered, width, height);
        }
    }
    Err(String::from("it offers no NV12 output"))
}

fn layout(
    transform: &IMFTransform,
    output: &IMFMediaType,
    width: u32,
    height: u32,
) -> Result<Layout> {
    // SAFETY: reads one value of the output type.
    let size = unsafe { output.GetUINT64(&MF_MT_FRAME_SIZE) }
        .ok()
        .filter(|&s| (s >> 32) != 0 && (s & 0xffff_ffff) != 0)
        .unwrap_or((u64::from(width) << 32) | u64::from(height));
    let (width, height) = ((size >> 32) as usize, (size & 0xffff_ffff) as usize);
    // SAFETY: as above; the value is a signed stride, stored unsigned.
    let stride = unsafe { output.GetUINT32(&MF_MT_DEFAULT_STRIDE) }
        .ok()
        .map(|s| s as i32)
        .filter(|&s| s > 0)
        .map(|s| s as usize);
    // SAFETY: asks about output stream 0.
    let info = unsafe { transform.GetOutputStreamInfo(0) }.map_err(failed("the output"))?;
    let own =
        (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32;
    let picture = stride.unwrap_or(width).max(width) * (height + height.div_ceil(2));
    let space = (info.dwFlags & own == 0).then(|| (info.cbSize as usize).max(picture));
    Ok(Layout {
        width,
        height,
        stride,
        space,
    })
}
