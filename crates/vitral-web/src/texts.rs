// SPDX-License-Identifier: AGPL-3.0-only
//! What the page says, in each of its languages ([`crate::lang`]): one
//! table a language, in `texts/<language>.rs`.

mod de;
mod en;
mod es;
mod fr;
mod hi;
mod id;
mod it;
mod ja;
mod ko;
mod nl;
mod pl;
mod pt;
mod ru;
mod tr;
mod uk;
mod vi;
mod zh_hans;
mod zh_hant;

/// Texts shown on the page, in one language.
pub struct Texts {
    pub waiting: &'static str,
    pub code_hint: &'static str,
    pub disconnected: &'static str,
    /// A link closed before it showed the screen.
    pub unreached: &'static str,
    /// The browser keeps this page from reaching the local network.
    pub network_refused: &'static str,
    /// The same on a phone or tablet, whose browser has its settings in its
    /// menu.
    pub network_refused_phone: &'static str,
    /// The browser asks whether this page may reach the local network.
    pub network_ask: &'static str,
    /// The link to the page the computer serves itself.
    pub open_computer: &'static str,
    /// Followed by ": " and the reason, as the link side says it.
    pub failed: &'static str,
    /// For a page from a website opened without a computer's address.
    pub scan: &'static str,
    pub stopped: &'static str,
    /// Linked, before the first picture: the computer prepares the screen.
    pub preparing: &'static str,
    pub replaced: &'static str,
    pub take_back: &'static str,
    pub replaced_by_tab: &'static str,
    pub use_here: &'static str,
    /// Pairing ended before the code was typed.
    pub unpaired: &'static str,
    pub new_code: &'static str,
    /// The user disconnected, from the corner menu.
    pub ended: &'static str,
    /// The cable was unplugged or the computer stopped answering after retries.
    pub lost: &'static str,
    /// The page has looked for the computer a while, and keeps looking:
    /// what to check.
    pub not_found: &'static str,
    pub connect_again: &'static str,
}

/// The texts in `language`, one of [`crate::lang::LANGUAGES`]; English for
/// any other.
pub fn of(language: &str) -> &'static Texts {
    match language {
        "es" => &es::ES,
        "pt" => &pt::PT,
        "fr" => &fr::FR,
        "de" => &de::DE,
        "it" => &it::IT,
        "nl" => &nl::NL,
        "pl" => &pl::PL,
        "ru" => &ru::RU,
        "uk" => &uk::UK,
        "tr" => &tr::TR,
        "zh-Hans" => &zh_hans::ZH_HANS,
        "zh-Hant" => &zh_hant::ZH_HANT,
        "ja" => &ja::JA,
        "ko" => &ko::KO,
        "id" => &id::ID,
        "vi" => &vi::VI,
        "hi" => &hi::HI,
        _ => &en::EN,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::LANGUAGES;

    /// Every text of `t`, named.
    fn fields(t: &Texts) -> [(&'static str, &'static str); 21] {
        [
            ("waiting", t.waiting),
            ("code_hint", t.code_hint),
            ("disconnected", t.disconnected),
            ("unreached", t.unreached),
            ("network_refused", t.network_refused),
            ("network_refused_phone", t.network_refused_phone),
            ("network_ask", t.network_ask),
            ("open_computer", t.open_computer),
            ("failed", t.failed),
            ("scan", t.scan),
            ("stopped", t.stopped),
            ("preparing", t.preparing),
            ("replaced", t.replaced),
            ("take_back", t.take_back),
            ("replaced_by_tab", t.replaced_by_tab),
            ("use_here", t.use_here),
            ("unpaired", t.unpaired),
            ("new_code", t.new_code),
            ("ended", t.ended),
            ("lost", t.lost),
            ("connect_again", t.connect_again),
        ]
    }

    /// The `{placeholders}` of a text, sorted.
    fn placeholders(text: &str) -> Vec<&str> {
        let mut found: Vec<&str> = text
            .split('{')
            .skip(1)
            .filter_map(|rest| rest.split_once('}').map(|(name, _)| name))
            .collect();
        found.sort_unstable();
        found
    }

    /// Names that stay as they are in every language.
    const KEPT: [&str; 2] = ["Vitral", "⋮"];

    #[test]
    fn every_language_has_every_text() {
        let english = fields(&en::EN);
        for language in LANGUAGES {
            let texts = of(language);
            assert!(
                language == "en" || fields(texts) != english,
                "{language} falls back to English"
            );
            for ((name, text), (_, source)) in fields(texts).into_iter().zip(english) {
                assert!(!text.trim().is_empty(), "{language}: {name} is empty");
                assert_eq!(
                    placeholders(text),
                    placeholders(source),
                    "{language}: {name} changes the placeholders"
                );
                for kept in KEPT {
                    assert_eq!(
                        text.contains(kept),
                        source.contains(kept),
                        "{language}: {name} does not keep {kept}"
                    );
                }
            }
        }
    }

    #[test]
    fn an_unknown_language_is_english() {
        assert!(fields(of("xx")) == fields(&en::EN));
        assert!(fields(of("")) == fields(&en::EN));
    }

    #[test]
    fn placeholders_are_read() {
        assert_eq!(placeholders("a {code} b {name}"), ["code", "name"]);
        assert!(placeholders("no braces").is_empty());
    }
}
