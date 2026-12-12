// SPDX-License-Identifier: AGPL-3.0-only
//! What the page says in German.

use super::Texts;

pub const DE: Texts = Texts {
    waiting: "Verbinden…",
    code_hint: "Gib diesen Code am Computer ein",
    disconnected: "Neu verbinden…",
    unreached: "Neu verbinden…",
    network_refused: "Dieser Browser lässt die Seite nicht auf Geräte in deinem Netzwerk \
                      zugreifen. Öffne mit der Schaltfläche unten die Seite des Computers \
                      selbst, die keine Berechtigung braucht; oder erlaube es hier: Klicke auf \
                      das Symbol links neben der Adresse, dann auf Website-Einstellungen, \
                      Zugriff auf lokales Netzwerk, Zulassen. Die Seite verbindet sich dann \
                      von selbst.",
    network_refused_phone: "Dieser Browser lässt die Seite nicht auf Geräte in deinem \
                            Netzwerk zugreifen. Öffne mit der Schaltfläche unten die Seite \
                            des Computers selbst, die keine Berechtigung braucht; oder \
                            erlaube es hier: Öffne das Menü des Browsers (⋮), Einstellungen, \
                            Website-Einstellungen, Zugriff auf lokales Netzwerk, und erlaube \
                            diese Website. Die Seite verbindet sich dann von selbst.",
    network_ask: "Der Browser fragt, ob diese Seite auf Geräte in deinem Netzwerk zugreifen \
                  darf: Tippe auf Zulassen, und die Seite verbindet sich von selbst. Erscheint \
                  keine Frage, öffne die Seite des Computers.",
    open_computer: "Seite des Computers öffnen",
    failed: "Verbindung fehlgeschlagen",
    scan: "Scanne den QR-Code, den der Computer zeigt, um dich mit ihm zu verbinden.",
    stopped: "Der Computer teilt seinen Bildschirm nicht mehr.",
    preparing: "Wird vorbereitet…",
    replaced: "Ein anderes Gerät hat diesen Bildschirm übernommen.",
    take_back: "Zurückholen",
    replaced_by_tab: "Vitral ist in einem anderen Tab dieses Browsers geöffnet.",
    use_here: "Hier verwenden",
    unpaired: "Die Kopplung wurde nicht abgeschlossen: Der Code wurde nicht rechtzeitig oder \
               falsch eingegeben, oder ein anderes Gerät wollte sich koppeln.",
    new_code: "Neuen Code anzeigen",
    ended: "Getrennt.",
    lost: "Verbindung zum Computer verloren.",
    not_found:
        "Computer nicht gefunden. Prüfe, ob Vitral noch teilt und ob beide im selben WLAN sind.",
    connect_again: "Erneut verbinden",
};
