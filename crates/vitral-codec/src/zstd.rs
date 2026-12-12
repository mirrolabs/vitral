// SPDX-License-Identifier: AGPL-3.0-only
//! Zstandard for [`vitral_proto::Encoding::Zstd`]: the uncompressed size as
//! a `u32`, then one Zstandard frame.
//!
//! Zstandard is smaller than LZ4 for large updates (about half for a full
//! screen of text or tables) but slower to decode. It pays off when the
//! link, not the receiver, is the bottleneck.
//!
//! Decoding checks the frame header before allocating anything: no
//! dictionary unless asked for, a window of at most [`MAX_WINDOW`], and a
//! content size, if present, equal to the expected size. Exactly the
//! expected bytes are decoded; any more is an error.

use std::io::Read;

use crate::CodecError;

/// The largest window, in bytes, a frame may ask the decoder to keep.
pub const MAX_WINDOW: u64 = 8 << 20;
/// Zstandard's magic number, little-endian.
const MAGIC: u32 = 0xFD2F_B528;
/// The compression level of updates: fast, and still smaller than LZ4.
#[cfg(feature = "zstd-encode")]
const LEVEL: i32 = 1;
/// The compression level of planar updates with the built-in dictionary,
/// sent only on slow links.
#[cfg(feature = "zstd-encode")]
const DICT_LEVEL: i32 = 3;
/// The built-in 16 KiB Zstandard dictionary, trained by
/// `scripts/ui-dict.sh` on the planar differences of synthetic desktop
/// pictures.
static UI_DICT: &[u8] = include_bytes!("ui_dict.zstd");
/// The identifier the built-in dictionary carries, which every frame
/// compressed with it must name (spec §5.6.1). A new dictionary needs a new
/// identifier.
pub const UI_DICT_ID: u32 = 0x5654_0001;

/// Compresses `bytes` as one size-prepended Zstandard frame, or returns
/// `None` if compression fails or `bytes` is longer than a `u32` length.
#[cfg(feature = "zstd-encode")]
pub fn encode(bytes: &[u8]) -> Option<Vec<u8>> {
    let frame = ::zstd::bulk::compress(bytes, LEVEL).ok()?;
    let mut out = Vec::with_capacity(4 + frame.len());
    out.extend_from_slice(&u32::try_from(bytes.len()).ok()?.to_le_bytes());
    out.extend_from_slice(&frame);
    Some(out)
}

/// Compresses `bytes` with the built-in dictionary as one size-prepended
/// Zstandard frame, or returns `None` on failure.
///
/// Each thread keeps one compressor, so the dictionary tables are built
/// once.
#[cfg(feature = "zstd-encode")]
pub fn encode_with_ui_dict(bytes: &[u8]) -> Option<Vec<u8>> {
    thread_local! {
        static COMP: std::cell::RefCell<Option<::zstd::bulk::Compressor<'static>>> =
            const { std::cell::RefCell::new(None) };
    }
    let frame = COMP.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = ::zstd::bulk::Compressor::with_dictionary(DICT_LEVEL, UI_DICT).ok();
        }
        slot.as_mut()?.compress(bytes).ok()
    })?;
    let mut out = Vec::with_capacity(4 + frame.len());
    out.extend_from_slice(&u32::try_from(bytes.len()).ok()?.to_le_bytes());
    out.extend_from_slice(&frame);
    Some(out)
}

/// Decodes a size-prepended frame that uses no dictionary into exactly
/// `out.len()` bytes.
pub fn decode(data: &[u8], out: &mut [u8]) -> Result<(), CodecError> {
    decode_inner(data, out, false)
}

/// Decodes a size-prepended frame compressed with the built-in dictionary
/// into exactly `out.len()` bytes.
pub fn decode_with_ui_dict(data: &[u8], out: &mut [u8]) -> Result<(), CodecError> {
    decode_inner(data, out, true)
}

fn decode_inner(data: &[u8], out: &mut [u8], use_dict: bool) -> Result<(), CodecError> {
    let expected = out.len();
    let (size, frame) = data.split_at_checked(4).ok_or(CodecError::Corrupt)?;
    let claimed = u32::from_le_bytes([size[0], size[1], size[2], size[3]]) as usize;
    if claimed != expected {
        return Err(CodecError::SizeMismatch {
            expected,
            found: claimed,
        });
    }
    check_header(frame, expected as u64, use_dict)?;
    let mut frame_decoder = ruzstd::decoding::FrameDecoder::new();
    if use_dict {
        let dict =
            ruzstd::decoding::Dictionary::decode_dict(UI_DICT).map_err(|_| CodecError::Corrupt)?;
        frame_decoder
            .add_dict(dict)
            .map_err(|_| CodecError::Corrupt)?;
    }
    let mut decoder = ruzstd::decoding::StreamingDecoder::new_with_decoder(frame, frame_decoder)
        .map_err(|_| CodecError::Corrupt)?;
    decoder.read_exact(out).map_err(|_| CodecError::Corrupt)?;
    let mut more = [0u8; 1];
    if !matches!(decoder.read(&mut more), Ok(0)) {
        return Err(CodecError::Corrupt);
    }
    Ok(())
}

/// Checks a frame's header (RFC 8878, section 3.1.1.1) before decoding.
/// With `allow_dict`, the frame must name [`UI_DICT_ID`].
fn check_header(frame: &[u8], expected: u64, allow_dict: bool) -> Result<(), CodecError> {
    let magic = frame.get(..4).ok_or(CodecError::Corrupt)?;
    if u32::from_le_bytes([magic[0], magic[1], magic[2], magic[3]]) != MAGIC {
        return Err(CodecError::Corrupt);
    }
    let descriptor = *frame.get(4).ok_or(CodecError::Corrupt)?;
    let size_flag = descriptor >> 6;
    let single_segment = descriptor & 0x20 != 0;
    let dict_flag = descriptor & 0x03;
    if (dict_flag != 0 && !allow_dict) || descriptor & 0x08 != 0 {
        // An unexpected dictionary, or the reserved bit.
        return Err(CodecError::Corrupt);
    }
    let mut at = 5;
    let window = if single_segment {
        None
    } else {
        let w = *frame.get(at).ok_or(CodecError::Corrupt)?;
        at += 1;
        let base = 1u64 << (10 + u64::from(w >> 3));
        Some(base + base / 8 * u64::from(w & 7))
    };
    let dict_bytes = match dict_flag {
        0 => 0,
        1 => 1,
        2 => 2,
        _ => 4,
    };
    let dict_id = frame.get(at..at + dict_bytes).ok_or(CodecError::Corrupt)?;
    if allow_dict {
        let mut id = [0u8; 4];
        id[..dict_bytes].copy_from_slice(dict_id);
        if u32::from_le_bytes(id) != UI_DICT_ID {
            // No dictionary, or another one: this receiver cannot decode it.
            return Err(CodecError::Corrupt);
        }
    }
    at += dict_bytes;
    let size_bytes = match (size_flag, single_segment) {
        (0, false) => 0,
        (0, true) => 1,
        (1, _) => 2,
        (2, _) => 4,
        _ => 8,
    };
    let content = match frame.get(at..at + size_bytes) {
        Some(b) if size_bytes > 0 => {
            let mut v = [0u8; 8];
            v[..size_bytes].copy_from_slice(b);
            let mut size = u64::from_le_bytes(v);
            if size_bytes == 2 {
                size += 256;
            }
            Some(size)
        }
        Some(_) => None,
        None => return Err(CodecError::Corrupt),
    };
    if content.is_some_and(|size| size != expected) {
        return Err(CodecError::SizeMismatch {
            expected: expected as usize,
            found: content.unwrap_or(0) as usize,
        });
    }
    // A single segment's window is its content.
    let window = window.or(content).ok_or(CodecError::Corrupt)?;
    if window > MAX_WINDOW.max(expected) {
        return Err(CodecError::Corrupt);
    }
    Ok(())
}

#[cfg(all(test, feature = "zstd-encode"))]
mod tests {
    use super::*;

    /// `data` decoded into `expected` bytes.
    fn decoded(data: &[u8], expected: usize) -> Result<Vec<u8>, CodecError> {
        let mut out = vec![0; expected];
        decode(data, &mut out).map(|()| out)
    }

    #[test]
    fn a_frame_is_exact_and_checked_before_decoding() {
        let bytes: Vec<u8> = (0..300_000u32)
            .flat_map(|i| (i / 97).to_le_bytes())
            .collect();
        let data = encode(&bytes).unwrap();
        assert!(data.len() < bytes.len() / 4);
        assert_eq!(decoded(&data, bytes.len()).unwrap(), bytes);
        // Claimed another size, before or inside the frame.
        assert!(decoded(&data, bytes.len() - 4).is_err());
        let mut lying = data.clone();
        lying[..4].copy_from_slice(&1u32.to_le_bytes());
        assert!(decoded(&lying, 1).is_err());
        // Cut short, or with more after it.
        assert!(decoded(&data[..data.len() - 3], bytes.len()).is_err());
        let mut longer = encode(&[bytes.clone(), vec![7; 64]].concat()).unwrap();
        longer[..4].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
        assert!(decoded(&longer, bytes.len()).is_err());
    }

    #[test]
    fn the_ui_dictionary_carries_its_identifier_and_frames_name_it() {
        assert_eq!(UI_DICT[..4], 0xEC30_A437u32.to_le_bytes());
        assert_eq!(UI_DICT[4..8], UI_DICT_ID.to_le_bytes());
        let bytes: Vec<u8> = (0..4096u32).map(|i| (i % 7) as u8).collect();
        let data = encode_with_ui_dict(&bytes).unwrap();
        let mut out = vec![0; bytes.len()];
        decode_with_ui_dict(&data, &mut out).unwrap();
        assert_eq!(out, bytes);
        // A frame without the dictionary is refused where one is expected.
        let plain = encode(&bytes).unwrap();
        assert!(decode_with_ui_dict(&plain, &mut out).is_err());
        // Another dictionary's identifier is refused before decoding: the
        // size, the magic, the descriptor, the window byte if any, the id.
        let mut other = data.clone();
        let at = 4 + 5 + usize::from(other[4 + 4] & 0x20 == 0);
        other[at] ^= 0x01;
        assert!(decode_with_ui_dict(&other, &mut out).is_err());
    }

    #[test]
    fn a_window_too_large_is_refused_unread() {
        // Magic, a descriptor with a window byte and no content size, and a
        // window of 1 GiB (exponent 20).
        let mut frame = MAGIC.to_le_bytes().to_vec();
        frame.extend_from_slice(&[0x00, 20 << 3, 0, 0, 0]);
        assert!(check_header(&frame, 4096, false).is_err());
        let mut data = 4096u32.to_le_bytes().to_vec();
        data.extend_from_slice(&frame);
        assert!(decoded(&data, 4096).is_err());
    }
}
