// SPDX-License-Identifier: AGPL-3.0-only
//! The languages the window speaks: their codes and names, the one a
//! locale names, and the one in use, which the user can choose.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// The languages the window speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    En,
    Es,
    Pt,
    Fr,
    De,
    It,
    Nl,
    Pl,
    Tr,
    Id,
    Vi,
    Ru,
    Uk,
    Hi,
    /// Chinese in simplified characters.
    ZhHans,
    /// Chinese in traditional characters.
    ZhHant,
    Ja,
    Ko,
}

impl Language {
    /// Every language, in the order of their list: those in Latin letters
    /// first.
    pub const ALL: [Language; 18] = [
        Language::En,
        Language::Es,
        Language::Pt,
        Language::Fr,
        Language::De,
        Language::It,
        Language::Nl,
        Language::Pl,
        Language::Tr,
        Language::Id,
        Language::Vi,
        Language::Ru,
        Language::Uk,
        Language::Hi,
        Language::ZhHans,
        Language::ZhHant,
        Language::Ja,
        Language::Ko,
    ];

    /// The code, as in `LANG` and as remembered: two letters, and the
    /// script for Chinese.
    pub fn code(self) -> &'static str {
        match self {
            Language::En => "en",
            Language::Es => "es",
            Language::Pt => "pt",
            Language::Fr => "fr",
            Language::De => "de",
            Language::It => "it",
            Language::Nl => "nl",
            Language::Pl => "pl",
            Language::Tr => "tr",
            Language::Id => "id",
            Language::Vi => "vi",
            Language::Ru => "ru",
            Language::Uk => "uk",
            Language::Hi => "hi",
            Language::ZhHans => "zh-Hans",
            Language::ZhHant => "zh-Hant",
            Language::Ja => "ja",
            Language::Ko => "ko",
        }
    }

    /// The language's name in itself, as the list of languages shows it.
    pub fn name(self) -> &'static str {
        match self {
            Language::En => "English",
            Language::Es => "Español",
            Language::Pt => "Português",
            Language::Fr => "Français",
            Language::De => "Deutsch",
            Language::It => "Italiano",
            Language::Nl => "Nederlands",
            Language::Pl => "Polski",
            Language::Tr => "Türkçe",
            Language::Id => "Bahasa Indonesia",
            Language::Vi => "Tiếng Việt",
            Language::Ru => "Русский",
            Language::Uk => "Українська",
            Language::Hi => "हिन्दी",
            Language::ZhHans => "简体中文",
            Language::ZhHant => "繁體中文",
            Language::Ja => "日本語",
            Language::Ko => "한국어",
        }
    }

    /// The language a locale names, if the window speaks it: a POSIX one
    /// such as `es_CO.UTF-8` or `zh_TW.UTF-8`, one of BCP 47 such as
    /// `pt-BR` or `zh-Hant-HK` (as Windows gives), or one of Windows' older
    /// names such as `Chinese (Traditional)_Taiwan.950`. Chinese is
    /// traditional where the script says so, or else in Taiwan, Hong Kong
    /// and Macao; simplified otherwise.
    pub fn of(locale: &str) -> Option<Self> {
        let locale = locale.trim().split(['.', '@']).next()?.to_ascii_lowercase();
        let mut parts = locale.split(['_', '-']).map(str::trim);
        let first = parts.next()?;
        let rest: Vec<&str> = parts.collect();
        let named = |words: &[&str]| words.iter().any(|w| rest.contains(w));
        let (language, region) = match first.split_once(" (") {
            // `Chinese (Simplified)`: the script in brackets.
            Some((language, script)) => (language, Some(script.trim_end_matches(')'))),
            None => (first, None),
        };
        match language {
            "zh" | "chinese" => {
                let traditional = if named(&["hans"]) || region == Some("simplified") {
                    false
                } else {
                    named(&TRADITIONAL) || region == Some("traditional")
                };
                Some(if traditional {
                    Language::ZhHant
                } else {
                    Language::ZhHans
                })
            }
            // Indonesian's code before 1989, which some systems still give.
            "in" => Some(Language::Id),
            _ => Self::ALL
                .into_iter()
                .find(|l| l.code() == language || Self::english_name(*l) == Some(language)),
        }
    }

    /// The name Windows' older locales give the language, in English.
    fn english_name(self) -> Option<&'static str> {
        Some(match self {
            Language::En => "english",
            Language::Es => "spanish",
            Language::Pt => "portuguese",
            Language::Fr => "french",
            Language::De => "german",
            Language::It => "italian",
            Language::Nl => "dutch",
            Language::Pl => "polish",
            Language::Tr => "turkish",
            Language::Id => "indonesian",
            Language::Vi => "vietnamese",
            Language::Ru => "russian",
            Language::Uk => "ukrainian",
            Language::Hi => "hindi",
            Language::Ja => "japanese",
            Language::Ko => "korean",
            Language::ZhHans | Language::ZhHant => return None,
        })
    }
}

/// What names traditional Chinese in a locale: its script, or the regions
/// that write it, by code and by Windows' older names.
const TRADITIONAL: [&str; 7] = [
    "hant",
    "tw",
    "hk",
    "mo",
    "taiwan",
    "hong kong sar",
    "macao sar",
];

/// Whether the window speaks Turkish, whose capital of `i` is `İ`.
static TURKISH: AtomicBool = AtomicBool::new(false);

/// Says which language the window speaks, for [`caps`].
pub fn speak(language: Language) {
    TURKISH.store(language == Language::Tr, Ordering::Relaxed);
}

/// `text` in capitals, as labels show it, by the rules of the language in
/// use: in Turkish, `i` becomes `İ` and `ı` becomes `I`.
pub fn caps(text: &str) -> String {
    upper(text, TURKISH.load(Ordering::Relaxed))
}

fn upper(text: &str, turkish: bool) -> String {
    if turkish {
        text.replace('i', "İ").to_uppercase()
    } else {
        text.to_uppercase()
    }
}

/// The language to speak: the one the user chose, else the system's, else
/// English.
pub fn chosen() -> Language {
    saved().unwrap_or_else(system)
}

/// The system's language: the first of `LANG` and its kin that names one,
/// as on Linux, else the system's own setting, as on Windows.
fn system() -> Language {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .find_map(|l| Language::of(&l))
        .or_else(|| sys_locale::get_locale().and_then(|l| Language::of(&l)))
        .unwrap_or(Language::En)
}

/// Where the chosen language is kept ([`crate::config`]).
fn file() -> Option<PathBuf> {
    crate::config::file("language")
}

fn saved() -> Option<Language> {
    read(&file()?)
}

/// Remembers `language` for the next time; a failure only means it is not
/// remembered.
pub fn save(language: Language) {
    if let Some(file) = file() {
        write(&file, language);
    }
}

fn read(file: &Path) -> Option<Language> {
    Language::of(crate::config::read(file)?.trim())
}

fn write(file: &Path, language: Language) {
    crate::config::write(file, language.code());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locales_name_their_language() {
        let cases = [
            ("es_CO.UTF-8", Some(Language::Es)),
            ("pt-PT", Some(Language::Pt)),
            ("pt-BR", Some(Language::Pt)),
            ("DE", Some(Language::De)),
            ("de_DE@euro", Some(Language::De)),
            ("it_IT.UTF-8", Some(Language::It)),
            ("nl-BE", Some(Language::Nl)),
            ("pl_PL", Some(Language::Pl)),
            ("ru_RU.UTF-8", Some(Language::Ru)),
            ("uk-UA", Some(Language::Uk)),
            ("tr_TR", Some(Language::Tr)),
            ("id-ID", Some(Language::Id)),
            ("in_ID", Some(Language::Id)),
            ("vi_VN", Some(Language::Vi)),
            ("ja-JP", Some(Language::Ja)),
            ("ko_KR.UTF-8", Some(Language::Ko)),
            ("hi-IN", Some(Language::Hi)),
            ("zh", Some(Language::ZhHans)),
            ("zh-CN", Some(Language::ZhHans)),
            ("zh_SG.UTF-8", Some(Language::ZhHans)),
            ("zh-Hans", Some(Language::ZhHans)),
            ("zh-Hans-HK", Some(Language::ZhHans)),
            ("zh_TW", Some(Language::ZhHant)),
            ("zh_TW.UTF-8", Some(Language::ZhHant)),
            ("zh-HK", Some(Language::ZhHant)),
            ("zh-MO", Some(Language::ZhHant)),
            ("zh-Hant", Some(Language::ZhHant)),
            ("zh-Hant-TW", Some(Language::ZhHant)),
            ("German_Germany.1252", Some(Language::De)),
            ("Chinese (Traditional)_Taiwan.950", Some(Language::ZhHant)),
            ("Chinese (Simplified)_China.936", Some(Language::ZhHans)),
            ("Japanese_Japan.932", Some(Language::Ja)),
            ("xx", None),
            ("C", None),
            ("C.UTF-8", None),
            ("POSIX", None),
            ("e", None),
            ("", None),
        ];
        for (locale, language) in cases {
            assert_eq!(Language::of(locale), language, "{locale}");
        }
    }

    #[test]
    fn every_code_names_its_language() {
        for language in Language::ALL {
            assert_eq!(Language::of(language.code()), Some(language));
        }
    }

    #[test]
    fn the_chosen_language_is_remembered() {
        let dir = std::env::temp_dir().join(format!("vitral-language-{}", std::process::id()));
        let file = dir.join("vitral").join("language");
        assert_eq!(read(&file), None);
        write(&file, Language::Fr);
        assert_eq!(read(&file), Some(Language::Fr));
        write(&file, Language::ZhHant);
        assert_eq!(read(&file), Some(Language::ZhHant));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn turkish_capitals_keep_the_dot() {
        assert_eq!(upper("gelişmiş", true), "GELİŞMİŞ");
        assert_eq!(upper("ışık", true), "IŞIK");
        assert_eq!(upper("gelişmiş", false), "GELIŞMIŞ");
    }
}
