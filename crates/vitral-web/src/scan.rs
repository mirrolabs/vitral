// SPDX-License-Identifier: AGPL-3.0-only
//! Reading the computer's QR code with the device's camera, in the page:
//! the page kept on a home screen connects to a computer whose address
//! changed without leaving it. The camera's pictures are read here, on
//! the device, and go nowhere.

/// The text of the QR code in `rgba`, a picture `width` by `height` pixels
/// of four bytes each (red, green, blue, alpha), if it shows one.
pub fn read_qr(rgba: &[u8], width: usize, height: usize) -> Option<String> {
    if width == 0 || height == 0 || rgba.len() < width * height * 4 {
        return None;
    }
    let gray = |x: usize, y: usize| {
        let p = &rgba[(y * width + x) * 4..][..3];
        ((u32::from(p[0]) * 77 + u32::from(p[1]) * 150 + u32::from(p[2]) * 29) >> 8) as u8
    };
    let mut picture = rqrr::PreparedImage::prepare_from_greyscale(width, height, gray);
    picture
        .detect_grids()
        .iter()
        .find_map(|grid| grid.decode().ok().map(|(_, text)| text))
}

/// The address of a computer, as the fragment of this page's address, from
/// the text of a QR code a computer shows (docs/browser-link.md): an
/// address that names one in its fragment; `None` for any other text. The
/// page's host does not matter, so codes of senders that serve their own
/// page, or name another one, are read the same.
pub fn computer_in(text: &str) -> Option<String> {
    let (_, fragment) = text.trim().split_once('#')?;
    crate::convert::sender_from_fragment(fragment)?;
    Some(format!("#{fragment}"))
}

/// For the page's scanner (`scan.js`): the address of the computer in a
/// picture of the camera, RGBA, as the fragment of this page's address.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(js_name = computerInPicture)]
pub fn computer_in_picture(rgba: &[u8], width: u32, height: u32) -> Option<String> {
    computer_in(&read_qr(rgba, width as usize, height as usize)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZEROS: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

    #[test]
    fn a_computers_code_gives_its_address_and_any_other_text_none() {
        let url = format!("https://vitral.sh/receiver/#v=0&a=192.168.1.5:7421&h={ZEROS}");
        assert_eq!(
            computer_in(&url).as_deref(),
            Some(format!("#v=0&a=192.168.1.5:7421&h={ZEROS}").as_str())
        );
        assert_eq!(computer_in("https://example.com/"), None);
        assert_eq!(computer_in("https://example.com/#v=1&a=x&h=y"), None);
        assert_eq!(computer_in("hello"), None);
    }

    #[test]
    fn a_code_naming_another_page_gives_the_same_address() {
        let fragment = format!("#v=0&a=192.168.1.5:7421&h={ZEROS}&u=10.55.0.2:7421");
        for page in [
            "https://vitral.sh/receiver/",
            "https://screens.example.org/vitral/",
        ] {
            assert_eq!(
                computer_in(&format!("{page}{fragment}")).as_deref(),
                Some(fragment.as_str()),
                "{page}"
            );
        }
    }

    #[test]
    fn a_picture_of_a_code_is_read() {
        // A code drawn as a camera would see it: four pixels a module, a
        // quiet zone around it, on RGBA.
        let text = "https://vitral.sh/receiver/#v=0&a=10.0.0.2:7421";
        let modules = code_of(text);
        let side = modules.len();
        let (scale, quiet) = (4, 4);
        let size = (side + 2 * quiet) * scale;
        let mut rgba = vec![255u8; size * size * 4];
        for (y, row) in modules.iter().enumerate() {
            for (x, &dark) in row.iter().enumerate() {
                if !dark {
                    continue;
                }
                for dy in 0..scale {
                    for dx in 0..scale {
                        let (px, py) = ((x + quiet) * scale + dx, (y + quiet) * scale + dy);
                        let i = (py * size + px) * 4;
                        rgba[i..i + 3].copy_from_slice(&[0, 0, 0]);
                    }
                }
            }
        }
        assert_eq!(read_qr(&rgba, size, size).as_deref(), Some(text));
        assert_eq!(read_qr(&vec![255u8; size * size * 4], size, size), None);
        assert_eq!(read_qr(&rgba, size + 1, size), None, "too few pixels");
    }

    /// The modules of a QR code of `text`, dark as true.
    fn code_of(text: &str) -> Vec<Vec<bool>> {
        let code = qrcode::QrCode::new(text.as_bytes()).expect("a code");
        let width = code.width();
        let colors = code.to_colors();
        colors
            .chunks(width)
            .map(|row| row.iter().map(|c| *c == qrcode::Color::Dark).collect())
            .collect()
    }
}
