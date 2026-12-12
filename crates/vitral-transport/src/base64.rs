// SPDX-License-Identifier: AGPL-3.0-only
//! Base64 encoding (RFC 4648): the standard alphabet with padding, as HTTP
//! uses it, and the URL-safe alphabet without padding, for addresses.

/// The standard alphabet (RFC 4648, section 4).
pub const STANDARD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
/// The URL-safe alphabet (RFC 4648, section 5).
pub const URL_SAFE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// `bytes` in base64 with `alphabet`; with `pad`, each group of three bytes
/// or fewer gives four characters, completed with `=`.
pub fn encode(bytes: &[u8], alphabet: &[u8; 64], pad: bool) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | (u32::from(b) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(alphabet[(n >> (18 - 6 * i)) as usize & 63]));
            } else if pad {
                out.push('=');
            }
        }
    }
    out
}

/// Unpadded base64url (RFC 4648, section 5), as certificate fingerprints
/// travel in the receiver page's address.
pub fn base64url(bytes: &[u8]) -> String {
    encode(bytes, URL_SAFE, false)
}

/// Padded base64 with the standard alphabet, as HTTP headers carry it.
pub fn base64(bytes: &[u8]) -> String {
    encode(bytes, STANDARD, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The examples of RFC 4648, section 10.
    const EXAMPLES: [(&str, &str); 7] = [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
    ];

    #[test]
    fn base64_follows_rfc_4648() {
        for (input, output) in EXAMPLES {
            assert_eq!(base64(input.as_bytes()), output);
        }
        assert_eq!(base64(b"ab"), "YWI=");
        assert_eq!(base64(&[0xfb, 0xff]), "+/8=");
    }

    #[test]
    fn base64url_follows_rfc_4648() {
        for (input, output) in EXAMPLES {
            assert_eq!(base64url(input.as_bytes()), output.trim_end_matches('='));
        }
        assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
        assert_eq!(base64url(&[0; 32]).len(), 43);
    }
}
