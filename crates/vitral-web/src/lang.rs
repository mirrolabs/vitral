// SPDX-License-Identifier: AGPL-3.0-only
//! The language the page speaks: the first of the browser's languages
//! (`navigator.languages`, in the user's order) that the page knows, else
//! English. Chinese is told apart by its script, or by its region where the
//! tag names no script; any other language by its primary subtag alone, so
//! `pt-PT` speaks the page's Portuguese and `fr-CA` its French. The page's
//! scripts choose the same way (`www/lang.js`).

/// The languages the page speaks, as BCP 47 tags; English, the fallback,
/// first.
pub const LANGUAGES: [&str; 18] = [
    "en", "es", "pt", "fr", "de", "it", "nl", "pl", "ru", "uk", "tr", "zh-Hans", "zh-Hant", "ja",
    "ko", "id", "vi", "hi",
];

/// The language for the browser's `tags`, in the user's order: the first
/// the page knows, else English.
pub fn pick<'a>(tags: impl IntoIterator<Item = &'a str>) -> &'static str {
    tags.into_iter().find_map(known).unwrap_or(LANGUAGES[0])
}

/// The language of the page that speaks `tag`, if any.
pub fn known(tag: &str) -> Option<&'static str> {
    let tag = tag.trim().to_ascii_lowercase().replace('_', "-");
    let mut parts = tag.split('-');
    match parts.next()? {
        "zh" => {
            let rest: Vec<&str> = parts.collect();
            let traditional = if rest.contains(&"hant") {
                true
            } else if rest.contains(&"hans") {
                false
            } else {
                rest.iter().any(|p| matches!(*p, "tw" | "hk" | "mo"))
            };
            Some(if traditional { "zh-Hant" } else { "zh-Hans" })
        }
        // Indonesian's former code, which some systems still send.
        "in" => Some("id"),
        primary => LANGUAGES.iter().copied().find(|l| *l == primary),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same cases as `scripts/texts-test.cjs` checks in `www/lang.js`.
    const CASES: [(&[&str], &str); 21] = [
        (&["pt-PT"], "pt"),
        (&["pt-BR"], "pt"),
        (&["zh-TW"], "zh-Hant"),
        (&["zh-HK"], "zh-Hant"),
        (&["zh-MO"], "zh-Hant"),
        (&["zh-Hant-CN"], "zh-Hant"),
        (&["zh"], "zh-Hans"),
        (&["zh-CN"], "zh-Hans"),
        (&["zh-SG"], "zh-Hans"),
        (&["zh-Hans-HK"], "zh-Hans"),
        (&["xx"], "en"),
        (&[], "en"),
        (&[""], "en"),
        (&["xx", "de-AT", "fr"], "de"),
        (&["en-GB", "es"], "en"),
        (&["ES-co"], "es"),
        (&["ja_JP"], "ja"),
        (&["in-ID"], "id"),
        (&["uk-UA"], "uk"),
        (&["hi-IN"], "hi"),
        (&["nb-NO", "nl-BE"], "nl"),
    ];

    #[test]
    fn picks_the_first_language_the_page_knows() {
        for (tags, wanted) in CASES {
            assert_eq!(pick(tags.iter().copied()), wanted, "{tags:?}");
        }
    }

    #[test]
    fn every_language_picks_itself() {
        for language in LANGUAGES {
            assert_eq!(known(language), Some(language));
        }
    }
}
