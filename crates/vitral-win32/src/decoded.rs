// SPDX-License-Identifier: AGPL-3.0-only
//! Pictures as video decoders give them back: NV12 at the coded size, which
//! may be larger than the picture (aligned to 16, say), turned into XRGB
//! (BT.709, limited range, as [`crate::nv12`] codes them) at the picture's
//! size.

/// One decoded NV12 picture: a plane of luma, `stride` bytes a row and
/// `height` rows, then interleaved Cb and Cr for each 2x2 block, half as
/// many rows of the same stride.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub data: Vec<u8>,
    /// Bytes from one row to the next, in both planes.
    pub stride: usize,
    /// The coded size: the pixels of each row, and the rows of luma.
    pub width: usize,
    pub height: usize,
}

impl Frame {
    /// True if `data` holds both planes of the frame's layout, and a row
    /// holds its pixels' luma and their pairs of Cb and Cr.
    fn complete(&self) -> bool {
        let luma = self.stride.checked_mul(self.height);
        let chroma = self.stride.checked_mul(self.height.div_ceil(2));
        let needed = luma.zip(chroma).and_then(|(l, c)| l.checked_add(c));
        self.stride >= self.width.div_ceil(2) * 2 && needed.is_some_and(|n| self.data.len() >= n)
    }
}

/// Writes `frame` into `out` as XRGB, `width` by `height`: the frame's top
/// left part where it is larger, black where it is smaller. Returns false,
/// and leaves `out` as it was, if the frame's data does not hold its layout.
pub fn to_xrgb(frame: &Frame, width: usize, height: usize, out: &mut Vec<u32>) -> bool {
    if !frame.complete() {
        return false;
    }
    out.clear();
    out.resize(width * height, 0);
    if width == 0 || height == 0 {
        return true;
    }
    // Large pictures in as many bands as the pool has threads, at most
    // eight, each an even number of rows, as `nv12` does it.
    let cores = rayon::current_num_threads().min(8);
    let band_rows = (height.div_ceil(cores) + 1) & !1;
    if width * height >= 256 * 192 && cores > 1 && height > band_rows {
        rayon::scope(|s| {
            for (band, rows) in out.chunks_mut(band_rows * width).enumerate() {
                s.spawn(move |_| convert_rows(frame, band * band_rows, width, rows));
            }
        });
    } else {
        convert_rows(frame, 0, width, out);
    }
    true
}

/// Converts the rows of `out`, `width` pixels each, from row `first` of the
/// frame on.
fn convert_rows(frame: &Frame, first: usize, width: usize, out: &mut [u32]) {
    let columns = width.min(frame.width);
    let (luma, chroma) = frame.data.split_at(frame.stride * frame.height);
    for (y, row) in (first..).zip(out.chunks_exact_mut(width)) {
        if y >= frame.height {
            break;
        }
        let ys = &luma[y * frame.stride..][..columns];
        let uvs = &chroma[(y / 2) * frame.stride..][..columns.div_ceil(2) * 2];
        for (x, (dst, &l)) in row.iter_mut().zip(ys).enumerate() {
            *dst = xrgb(l, uvs[x & !1], uvs[x | 1]);
        }
    }
}

/// BT.709 in limited range to 8-bit RGB, coefficients scaled by 256: the
/// inverse of [`crate::nv12`]'s.
fn xrgb(y: u8, cb: u8, cr: u8) -> u32 {
    let l = 298 * (i32::from(y) - 16) + 128;
    let (u, v) = (i32::from(cb) - 128, i32::from(cr) - 128);
    let r = (l + 459 * v) >> 8;
    let g = (l - 55 * u - 136 * v) >> 8;
    let b = (l + 541 * u) >> 8;
    let c = |x: i32| x.clamp(0, 255) as u32;
    (c(r) << 16) | (c(g) << 8) | c(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nv12;

    /// The picture `pixels`, `width` by `height`, coded to NV12 and laid
    /// out at `stride` bytes a row and `rows` rows, the extra filled with 0.
    fn coded(pixels: &[u32], width: usize, height: usize, stride: usize, rows: usize) -> Frame {
        let mut packed = Vec::new();
        assert!(nv12::from_xrgb(pixels, width, height, &mut packed));
        let mut data = vec![0u8; stride * (rows + rows / 2)];
        for y in 0..height {
            data[y * stride..][..width].copy_from_slice(&packed[y * width..][..width]);
        }
        for y in 0..height / 2 {
            let from = width * height + y * width;
            data[stride * rows + y * stride..][..width].copy_from_slice(&packed[from..][..width]);
        }
        Frame {
            data,
            stride,
            width: stride.min(width.next_multiple_of(16)),
            height: rows,
        }
    }

    fn decoded(frame: &Frame, width: usize, height: usize) -> Vec<u32> {
        let mut out = Vec::new();
        assert!(to_xrgb(frame, width, height, &mut out));
        out
    }

    #[test]
    fn black_white_and_grey_come_back_exact() {
        for colour in [0x0000_0000, 0x00ff_ffff, 0x0080_8080] {
            let frame = coded(&[colour; 4], 2, 2, 2, 2);
            assert_eq!(decoded(&frame, 2, 2), [colour; 4], "{colour:06x}");
        }
    }

    #[test]
    fn bt709_limited_values_take_their_colours() {
        let frame = |y, cb, cr| Frame {
            data: vec![y, y, y, y, cb, cr],
            stride: 2,
            width: 2,
            height: 2,
        };
        assert_eq!(decoded(&frame(16, 128, 128), 2, 2), [0; 4]);
        assert_eq!(decoded(&frame(235, 128, 128), 2, 2), [0x00ff_ffff; 4]);
        assert_eq!(decoded(&frame(126, 128, 128), 2, 2), [0x0080_8080; 4]);
        // Pure red in BT.709 limited range: Y 63, Cb 102, Cr 240.
        let red = decoded(&frame(63, 102, 240), 2, 2)[0];
        let (r, g, b) = (red >> 16, (red >> 8) & 0xff, red & 0xff);
        assert!(r >= 253 && g <= 2 && b <= 2, "{red:06x}");
    }

    #[test]
    fn red_survives_a_round_trip() {
        let frame = coded(&[0x00ff_0000; 4], 2, 2, 2, 2);
        for p in decoded(&frame, 2, 2) {
            let (r, g, b) = (p >> 16, (p >> 8) & 0xff, p & 0xff);
            assert!(r >= 253 && g <= 2 && b <= 2, "{p:06x}");
        }
    }

    #[test]
    fn a_coded_size_aligned_to_16_is_cropped() {
        // 30 by 18, coded as 32 by 32 with a stride of 64.
        let (w, h) = (30, 18);
        let pixels: Vec<u32> = (0..w * h)
            .map(|i| {
                if (i % w) / 2 % 2 == (i / w) / 2 % 2 {
                    0x00ff_ffff
                } else {
                    0
                }
            })
            .collect();
        let frame = coded(&pixels, w, h, 64, 32);
        assert_eq!(frame.width, 32);
        assert_eq!(decoded(&frame, w, h), pixels);
    }

    #[test]
    fn a_large_picture_in_bands_is_the_same_as_in_one() {
        let (w, h) = (640, 482);
        let pixels: Vec<u32> = (0..w * h)
            .map(|i| (i as u32).wrapping_mul(2_654_435_761) & 0x00ff_ffff)
            .collect();
        let frame = coded(&pixels, w, h, 640, 496);
        let banded = decoded(&frame, w, h);
        let mut whole = vec![0; w * h];
        convert_rows(&frame, 0, w, &mut whole);
        assert_eq!(banded, whole);
    }

    #[test]
    fn a_smaller_frame_leaves_the_rest_black() {
        let frame = coded(&[0x00ff_ffff; 4], 2, 2, 2, 2);
        let out = decoded(&frame, 4, 3);
        assert_eq!(out.len(), 12);
        assert_eq!(out[..2], [0x00ff_ffff; 2]);
        assert_eq!(out[4..6], [0x00ff_ffff; 2]);
        assert!(out[2..4].iter().chain(&out[6..]).all(|&p| p == 0));
    }

    #[test]
    fn a_frame_short_of_its_layout_is_refused() {
        let mut out = vec![7];
        let short = Frame {
            data: vec![0; 5],
            stride: 2,
            width: 2,
            height: 2,
        };
        assert!(!to_xrgb(&short, 2, 2, &mut out));
        let narrow = Frame {
            data: vec![0; 6],
            stride: 1,
            width: 2,
            height: 2,
        };
        assert!(!to_xrgb(&narrow, 2, 2, &mut out));
        assert_eq!(out, [7]);
    }
}
