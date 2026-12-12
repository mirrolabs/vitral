// SPDX-License-Identifier: AGPL-3.0-only
//! The page of a new issue, opened on the repository's bug report form
//! (`.github/ISSUE_TEMPLATE/bug_report.yml`) with what the application
//! knows already filled in: its version, the computer's system and the
//! report's file name, to be dragged in from the folder shown beside it.
//! The form takes each field's value from the query parameter named after
//! the field's `id`; text fields only.

use super::ISSUES_URL;

/// The bug report form's file name.
const FORM: &str = "bug_report.yml";

/// The page of a new issue on the bug report form, with `version`,
/// `computer` and the report's `file` name filled in.
pub fn url(version: &str, computer: &str, file: &str) -> String {
    format!(
        "{ISSUES_URL}?template={FORM}&version={}&computer={}&report-file={}",
        encode(version),
        encode(computer),
        encode(file)
    )
}

/// `text` as a URL's query value: every byte but the unreserved ones
/// (letters, digits, `-`, `.`, `_`, `~`) as `%XX`.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_form_is_filled_with_the_version_the_system_and_the_file() {
        let url = url(
            "0.1.0",
            "windows x86_64; Windows 11 Pro",
            "vitral-report-20261208-143005.txt",
        );
        assert_eq!(
            url,
            "https://github.com/mirrolabs/vitral/issues/new?template=bug_report.yml\
             &version=0.1.0&computer=windows%20x86_64%3B%20Windows%2011%20Pro\
             &report-file=vitral-report-20261208-143005.txt"
        );
    }

    #[test]
    fn accents_and_symbols_are_encoded_as_utf8() {
        assert_eq!(encode("¿Qué?"), "%C2%BFQu%C3%A9%3F");
        assert_eq!(encode("a&b=c#d+e"), "a%26b%3Dc%23d%2Be");
    }
}
