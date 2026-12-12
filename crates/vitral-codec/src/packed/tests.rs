// SPDX-License-Identifier: AGPL-3.0-only
//! Round-trip, compression-ratio, and hostile-input tests for [`super`].

use vitral_proto::Encoding;

use crate::{decode, encode, CodecError, Policy};

/// Synthetic code-editor frame: dark background, syntax-highlighted tokens,
/// line numbers and status bar (10 distinct colours, realistic 1280x200 band).
fn code_editor_band(w: u32, h: u32) -> Vec<u32> {
    let colors = [
        0x001e_1e1eu32, // bg
        0x0025_2526,    // gutter
        0x0000_7acc,    // status bar
        0x00d4_d4d4,    // text
        0x0056_9cd6,    // keyword
        0x00ce_9178,    // string
        0x006a_9955,    // comment
        0x004e_c9b0,    // type
        0x00dc_dcaa,    // fn
        0x0085_8585,    // line num
    ];
    let seed = 0x1234_5678u32;
    (0..h)
        .flat_map(|y| {
            (0..w).map(move |x| {
                if y >= h - 22 {
                    return colors[2];
                }
                if x < 56 {
                    return if y % 18 < 11 && x > 14 && x < 42 && (x + y) % 5 < 2 {
                        colors[9]
                    } else {
                        colors[1]
                    };
                }
                if y % 18 >= 12 {
                    return colors[0];
                }
                let word = (x - 56) / 48;
                let in_word = (x - 56) % 48 < 36;
                if !in_word || word > 14 {
                    return colors[0];
                }
                let hash = (y / 18)
                    .wrapping_mul(31)
                    .wrapping_add(word * 17)
                    .wrapping_add(seed);
                if (x + y * 3 + hash) % 7 < 3 {
                    colors[3 + (hash as usize % 6)]
                } else {
                    colors[0]
                }
            })
        })
        .collect()
}

/// Smooth photo/wallpaper-like texture with subtle noise and RGB gradients.
fn photo_band(w: u32, h: u32) -> Vec<u32> {
    let mut seed = 0x9e37_79b9u32;
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let jitter = ((seed >> 28) as i32) - 8;
            let r = ((x * 220 / w) as i32 + (y * 30 / h) as i32 + jitter / 4).clamp(0, 255) as u32;
            let g = ((x * 160 / w) as i32 + (y * 80 / h) as i32 + jitter / 4).clamp(0, 255) as u32;
            let b = ((y * 230 / h) as i32 + (x * 20 / w) as i32 + jitter / 4).clamp(0, 255) as u32;
            out.push((r << 16) | (g << 8) | b);
        }
    }
    out
}

#[test]
fn solid_rectangle_packs_to_five_bytes_and_round_trips() {
    let pixels = vec![0x001e_2a38; 2560 * 64];
    let (enc, data) = encode(&pixels, 2560, Policy::PreferPacked);
    assert_eq!(enc, Encoding::Packed);
    assert_eq!(data.len(), 5, "solid band must pack to 5 bytes");
    assert_eq!(decode(enc, &data, pixels.len(), 2560).unwrap(), pixels);

    // Non-zero constant top byte (0xFF) is preserved bit-for-bit.
    let alpha_pixels = vec![0xffaa_bbcc; 100];
    let (enc, data) = encode(&alpha_pixels, 10, Policy::PreferPacked);
    assert_eq!(enc, Encoding::Packed);
    assert_eq!(data.len(), 5);
    assert_eq!(decode(enc, &data, 100, 10).unwrap(), alpha_pixels);
}

#[test]
fn indexed_palette_shrinks_ui_and_handles_1_2_and_4_bit_depths() {
    for (colors, width, height) in [
        (vec![0x0010_1010u32, 0x00f0_f0f0], 63u32, 17u32), // 1-bit, non-multiple of 8
        (vec![0x0010_1010, 0x0020_3040, 0x0050_6070], 61, 19), // 2-bit (3 colors)
        (
            (0..16u32)
                .map(|i| 0xff00_0000 | (i * 0x0011_0f0d))
                .collect(),
            65,
            13,
        ), // 4-bit (16 colors)
    ] {
        let pixels: Vec<u32> = (0..width * height)
            .map(|i| colors[((i / 3) ^ (i / width)) as usize % colors.len()])
            .collect();
        let (enc, packed) = encode(&pixels, width, Policy::PreferPacked);
        assert_eq!(enc, Encoding::Packed);
        assert_eq!(
            decode(enc, &packed, pixels.len(), width).unwrap(),
            pixels,
            "round-trip failed for {} colors",
            colors.len()
        );
    }

    // Realistic code editor band: palette packing must beat LZ4 substantially.
    let (w, h) = (1280, 200);
    let editor = code_editor_band(w, h);
    let (_, lz4_data) = encode(&editor, w, Policy::PreferFiltered);
    let (enc, packed_data) = encode(&editor, w, Policy::PreferPacked);
    assert_eq!(enc, Encoding::Packed);
    assert_eq!(decode(enc, &packed_data, editor.len(), w).unwrap(), editor);
    assert!(
        packed_data.len() * 2 < lz4_data.len(),
        "expected >=2x win on code editor UI: packed={} vs filtered_lz4={}",
        packed_data.len(),
        lz4_data.len()
    );
}

#[test]
fn planar_green_sub_beats_plain_zstd_and_lz4_sub_on_rich_content() {
    let (w, h) = (640, 200);
    let photo = photo_band(w, h);
    let (_, lz4_sub) = encode(&photo, w, Policy::PreferFiltered);
    let (_, plain_zstd) = encode(&photo, w, Policy::Compact);
    let (enc_fast, packed_fast) = encode(&photo, w, Policy::PreferPacked);
    let (enc_compact, packed_compact) = encode(&photo, w, Policy::CompactPacked);

    assert_eq!(
        decode(enc_fast, &packed_fast, photo.len(), w).unwrap(),
        photo
    );
    assert_eq!(
        decode(enc_compact, &packed_compact, photo.len(), w).unwrap(),
        photo
    );
    assert_eq!(enc_compact, Encoding::Packed);
    assert!(
        packed_fast.len() < lz4_sub.len(),
        "planar LZ4 ({}) should beat Lz4Sub ({})",
        packed_fast.len(),
        lz4_sub.len()
    );
    #[cfg(feature = "zstd-encode")]
    assert!(
        packed_compact.len() * 10 < plain_zstd.len() * 8,
        "planar Zstd ({}) should beat plain Zstd ({}) by >=20%",
        packed_compact.len(),
        plain_zstd.len()
    );
    #[cfg(not(feature = "zstd-encode"))]
    let _ = plain_zstd;
}

#[test]
fn mixed_top_bytes_fall_back_losslessly() {
    let pixels = vec![0x0011_2233, 0xff11_2233, 0x0111_2233, 0x0211_2233];
    for policy in [Policy::PreferPacked, Policy::CompactPacked] {
        let (enc, data) = encode(&pixels, 4, policy);
        assert_ne!(enc, Encoding::Packed);
        assert_eq!(decode(enc, &data, pixels.len(), 4).unwrap(), pixels);
    }
}

#[test]
fn hostile_and_malformed_packed_payloads_never_panic() {
    let cases: &[&[u8]] = &[
        &[],
        &[0],
        &[0, 0, 1, 2],                                        // truncated solid
        &[0, 0, 1, 2, 3, 4],                                  // trailing solid byte
        &[99, 0, 1, 2, 3],                                    // unknown tag
        &[1, 0, 0, 1, 2, 3],                                  // palette count == 1 (invalid)
        &[1, 0, 16, 1, 2, 3],                                 // palette count == 17 (invalid)
        &[1, 0, 2, 0, 0, 0, 1, 1, 1, 2, 2, 2, 0b11_00_00_00], // index 3 out of 3-color palette
        &[2, 0, 1, 0, 0, 0, 1, 1, 1, 0xff, 0xff],             // corrupt LZ4 palette
        &[3, 0, 0xff, 0xff],                                  // corrupt LZ4 planar
        &[4, 0, 0, 0, 0, 0],                                  // corrupt Zstd planar
        &[5, 0, 0, 0, 0, 0],                                  // corrupt dict Zstd planar
    ];
    for &bad in cases {
        assert!(
            matches!(
                decode(Encoding::Packed, bad, 4, 4),
                Err(CodecError::Corrupt | CodecError::SizeMismatch { .. })
            ),
            "accepted malformed payload {bad:?}"
        );
    }
    assert!(decode(Encoding::Packed, &[0, 0, 1, 2, 3], 0, 1).is_err());
}

#[test]
fn compact_ui_dictionary_round_trips_and_never_grows_over_plain_compact() {
    let (w, h) = (128u32, 32u32);
    let mut ui = vec![0xFF1E_1E2Eu32; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            if (4..12).contains(&(y % 16)) && (x % 8) < 5 {
                let shade = ((x * 29 + y * 13) % 200) + 30;
                ui[(y * w + x) as usize] = 0xFF00_0000 | (shade << 16) | (shade << 8) | shade;
            }
        }
    }
    let (e_plain, plain) = encode(&ui, w, Policy::CompactPacked);
    let (e_dict, dict) = encode(&ui, w, Policy::CompactPackedDict);
    assert_eq!(e_plain, Encoding::Packed);
    assert_eq!(e_dict, Encoding::Packed);
    assert_eq!(decode(e_dict, &dict, ui.len(), w).unwrap(), ui);
    assert!(
        dict.len() <= plain.len(),
        "dict compact ({}) must never exceed plain compact ({})",
        dict.len(),
        plain.len()
    );
}
