// SPDX-License-Identifier: AGPL-3.0-only
//! What the page says in Dutch.

use super::Texts;

pub const NL: Texts = Texts {
    waiting: "Verbinden…",
    code_hint: "Typ deze code op de computer",
    disconnected: "Opnieuw verbinden…",
    unreached: "Opnieuw verbinden…",
    network_refused: "Deze browser laat de pagina geen apparaten in je netwerk bereiken. \
                      Open de eigen pagina van de computer met de knop hieronder, die geen \
                      toestemming nodig heeft; of sta het hier toe: klik op het pictogram \
                      links van het adres, dan Site-instellingen, Toegang tot lokaal netwerk, \
                      Toestaan. De pagina maakt dan zelf verbinding.",
    network_refused_phone: "Deze browser laat de pagina geen apparaten in je netwerk \
                            bereiken. Open de eigen pagina van de computer met de knop \
                            hieronder, die geen toestemming nodig heeft; of sta het hier toe: \
                            open het menu van de browser (⋮), Instellingen, \
                            Site-instellingen, Toegang tot lokaal netwerk, en sta deze site \
                            toe. De pagina maakt dan zelf verbinding.",
    network_ask: "De browser vraagt of deze pagina apparaten in je netwerk mag bereiken: tik \
                  op Toestaan en de pagina maakt zelf verbinding. Verschijnt er geen vraag, \
                  open dan de pagina van de computer.",
    open_computer: "Pagina van de computer openen",
    failed: "Verbinding mislukt",
    scan: "Scan de QR-code die de computer toont om verbinding te maken.",
    stopped: "De computer deelt zijn scherm niet meer.",
    preparing: "Voorbereiden…",
    replaced: "Een ander apparaat heeft dit scherm overgenomen.",
    take_back: "Terugnemen",
    replaced_by_tab: "Vitral is open in een ander tabblad van deze browser.",
    use_here: "Hier gebruiken",
    unpaired: "Koppelen is niet gelukt: de code is niet op tijd of verkeerd ingevoerd, of \
               een ander apparaat wilde koppelen.",
    new_code: "Nieuwe code tonen",
    ended: "Verbinding verbroken.",
    lost: "Verbinding met de computer verloren.",
    not_found: "Kan de computer niet vinden. Controleer of Vitral nog deelt en of beide op hetzelfde wifi-netwerk zitten.",
    connect_again: "Opnieuw verbinden",
};
