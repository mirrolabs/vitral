// SPDX-License-Identifier: AGPL-3.0-only
//! Pictures as binary PPM images, which tests compare byte for byte.

use std::io::{self, Write};

/// Writes `width` by `height` XRGB8888 pixels as a binary PPM image.
pub fn write_ppm(out: &mut impl Write, pixels: &[u32], width: u32, height: u32) -> io::Result<()> {
    write!(out, "P6\n{width} {height}\n255\n")?;
    for p in pixels {
        out.write_all(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8])?;
    }
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::write_ppm;

    #[test]
    fn pixels_become_rgb_after_a_header() {
        let mut out = Vec::new();
        write_ppm(&mut out, &[0x00ff_8001, 0xff01_0203], 2, 1).unwrap();
        assert_eq!(out, b"P6\n2 1\n255\n\xff\x80\x01\x01\x02\x03");
    }
}
