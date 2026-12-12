// SPDX-License-Identifier: AGPL-3.0-only
//! The coded formats video encoders are asked for, and what each looks
//! like: which pictures a decoder can start from, and whether a key frame
//! carries what a decoder needs before it.

/// A coded video format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// H.264, baseline profile, Annex B.
    H264,
    /// HEVC (H.265), Main profile, Annex B.
    Hevc,
    /// AV1, Main profile, a temporal unit of OBUs.
    Av1,
}

/// An H.264 IDR picture, which a decoder can start from.
const IDR: u8 = 5;
/// H.264's sequence parameter set, which a decoder needs before any picture.
const SPS: u8 = 7;
/// HEVC pictures a decoder can start from: IDR (two kinds) and CRA.
const HEVC_KEYS: [u8; 3] = [19, 20, 21];
/// HEVC's video parameter set, which comes first in a key frame.
const HEVC_VPS: u8 = 32;
/// AV1's sequence header OBU.
const AV1_SEQUENCE_HEADER: u8 = 1;

impl Format {
    /// The name in logs and messages.
    pub fn name(self) -> &'static str {
        match self {
            Format::H264 => "H.264",
            Format::Hevc => "HEVC",
            Format::Av1 => "AV1",
        }
    }

    /// True if `data` holds a picture a decoder can start from. AV1 says
    /// it only through the sample's clean point.
    pub fn starts(self, data: &[u8]) -> bool {
        match self {
            Format::H264 => units(data).iter().any(|b| b & 0x1f == IDR),
            Format::Hevc => units(data)
                .iter()
                .any(|b| HEVC_KEYS.contains(&((b >> 1) & 0x3f))),
            Format::Av1 => false,
        }
    }

    /// True if `data` carries what a decoder needs before a key frame: the
    /// parameter sets, or AV1's sequence header.
    pub fn has_headers(self, data: &[u8]) -> bool {
        match self {
            Format::H264 => units(data).iter().any(|b| b & 0x1f == SPS),
            Format::Hevc => units(data).iter().any(|b| (b >> 1) & 0x3f == HEVC_VPS),
            Format::Av1 => obu_types(data).contains(&AV1_SEQUENCE_HEADER),
        }
    }

    /// What goes before a key frame that lacks it, from the output type's
    /// sequence header: Annex B as it is; for AV1, the OBUs, without the
    /// four bytes of configuration (`av1C`) some encoders put first.
    pub fn headers(self, blob: Vec<u8>) -> Vec<u8> {
        match self {
            Format::Av1 if blob.first().is_some_and(|b| b & 0x80 != 0) => {
                blob.get(4..).map(<[u8]>::to_vec).unwrap_or_default()
            }
            _ => blob,
        }
    }
}

/// The first byte of each Annex B unit: its header.
fn units(stream: &[u8]) -> Vec<u8> {
    let mut found = Vec::new();
    let mut i = 0;
    while i + 3 < stream.len() {
        if stream[i..i + 3] == [0, 0, 1] {
            found.push(stream[i + 3]);
            i += 3;
        } else {
            i += 1;
        }
    }
    found
}

/// The types of the OBUs of an AV1 temporal unit, as far as each says its
/// size.
fn obu_types(mut data: &[u8]) -> Vec<u8> {
    let mut types = Vec::new();
    while let Some(&header) = data.first() {
        types.push((header >> 3) & 0x0f);
        let extension = usize::from(header & 0x04 != 0);
        if header & 0x02 == 0 {
            break;
        }
        let Some(rest) = data.get(1 + extension..) else {
            break;
        };
        let Some((size, read)) = leb128(rest) else {
            break;
        };
        let Some(next) = rest.get(read..).and_then(|r| r.get(size..)) else {
            break;
        };
        data = next;
    }
    types
}

/// A LEB128 number at the start of `data`, and how many bytes it took.
fn leb128(data: &[u8]) -> Option<(usize, usize)> {
    let mut value = 0usize;
    for (i, &byte) in data.iter().take(8).enumerate() {
        value |= usize::from(byte & 0x7f) << (7 * i);
        if byte & 0x80 == 0 {
            return Some((value, i + 1));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_are_found_after_three_and_four_byte_start_codes() {
        let stream = [0, 0, 0, 1, 0x67, 9, 0, 0, 1, 0x68, 8, 0, 0, 1, 0x65, 7];
        assert_eq!(units(&stream), [0x67, 0x68, 0x65]);
        assert!(units(&[1, 2, 3]).is_empty());
    }

    #[test]
    fn key_frames_and_headers_are_found_in_each_format() {
        // H.264: SPS, PPS, IDR.
        let h264 = [0, 0, 0, 1, 0x67, 9, 0, 0, 1, 0x68, 9, 0, 0, 1, 0x65, 9];
        assert!(Format::H264.starts(&h264));
        assert!(Format::H264.has_headers(&h264));
        assert!(!Format::H264.starts(&[0, 0, 1, 0x41, 9]));
        // HEVC: VPS, SPS, PPS, IDR_W_RADL; then a trailing picture.
        let hevc = [
            0, 0, 1, 0x40, 1, 9, 0, 0, 1, 0x42, 1, 9, 0, 0, 1, 0x44, 1, 9, 0, 0, 1, 0x26, 1, 9,
        ];
        assert!(Format::Hevc.starts(&hevc));
        assert!(Format::Hevc.has_headers(&hevc));
        assert!(!Format::Hevc.starts(&[0, 0, 1, 0x02, 1, 9]));
        assert!(!Format::Hevc.has_headers(&[0, 0, 1, 0x02, 1, 9]));
        // AV1: temporal delimiter, sequence header, frame.
        let av1 = [0x12, 0, 0x0a, 2, 7, 7, 0x32, 1, 9];
        assert!(Format::Av1.has_headers(&av1));
        assert!(!Format::Av1.has_headers(&[0x12, 0, 0x32, 1, 9]));
    }

    #[test]
    fn an_av1_configuration_record_is_left_out_of_its_headers() {
        let av1c = vec![0x81, 0, 0x0c, 0, 0x0a, 2, 7, 7];
        assert_eq!(Format::Av1.headers(av1c), [0x0a, 2, 7, 7]);
        let obus = vec![0x0a, 2, 7, 7];
        assert_eq!(Format::Av1.headers(obus.clone()), obus);
    }
}
