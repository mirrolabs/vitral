// SPDX-License-Identifier: AGPL-3.0-only
//! What the page says in Polish.

use super::Texts;

pub const PL: Texts = Texts {
    waiting: "Łączenie…",
    code_hint: "Wpisz ten kod na komputerze",
    disconnected: "Ponowne łączenie…",
    unreached: "Ponowne łączenie…",
    network_refused: "Ta przeglądarka nie pozwala stronie łączyć się z urządzeniami w Twojej \
                      sieci. Otwórz stronę samego komputera przyciskiem poniżej, który nie \
                      wymaga zgody; albo zezwól tutaj: kliknij ikonę po lewej stronie adresu, \
                      potem Ustawienia witryny, Dostęp do sieci lokalnej, Zezwalaj. Strona \
                      połączy się wtedy sama.",
    network_refused_phone: "Ta przeglądarka nie pozwala stronie łączyć się z urządzeniami w \
                            Twojej sieci. Otwórz stronę samego komputera przyciskiem poniżej, \
                            który nie wymaga zgody; albo zezwól tutaj: otwórz menu \
                            przeglądarki (⋮), Ustawienia, Ustawienia witryn, Dostęp do sieci \
                            lokalnej i zezwól tej witrynie. Strona połączy się wtedy sama.",
    network_ask: "Przeglądarka pyta, czy ta strona może łączyć się z urządzeniami w Twojej \
                  sieci: dotknij Zezwól, a strona połączy się sama. Jeśli pytanie się nie \
                  pojawi, otwórz stronę komputera.",
    open_computer: "Otwórz stronę komputera",
    failed: "Nie udało się połączyć",
    scan: "Zeskanuj kod QR wyświetlany przez komputer, aby się z nim połączyć.",
    stopped: "Komputer przestał udostępniać ekran.",
    preparing: "Przygotowywanie…",
    replaced: "Inne urządzenie przejęło ten ekran.",
    take_back: "Przejmij z powrotem",
    replaced_by_tab: "Vitral jest otwarty w innej karcie tej przeglądarki.",
    use_here: "Używaj tutaj",
    unpaired: "Parowanie nie zostało ukończone: kod nie został wpisany na czas, był błędny \
               albo inne urządzenie poprosiło o sparowanie.",
    new_code: "Pokaż nowy kod",
    ended: "Rozłączono.",
    lost: "Utracono połączenie z komputerem.",
    not_found: "Nie mogę znaleźć komputera. Sprawdź, czy Vitral nadal udostępnia ekran i czy oba urządzenia są w tej samej sieci Wi-Fi.",
    connect_again: "Połącz ponownie",
};
