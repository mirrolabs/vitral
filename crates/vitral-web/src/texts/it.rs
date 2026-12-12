// SPDX-License-Identifier: AGPL-3.0-only
//! What the page says in Italian.

use super::Texts;

pub const IT: Texts = Texts {
    waiting: "Connessione…",
    code_hint: "Digita questo codice sul computer",
    disconnected: "Riconnessione…",
    unreached: "Riconnessione…",
    network_refused: "Questo browser non permette alla pagina di raggiungere i dispositivi \
                      della tua rete. Apri la pagina del computer con il pulsante qui sotto, \
                      che non richiede autorizzazioni; oppure consentilo qui: fai clic \
                      sull’icona a sinistra dell’indirizzo, poi Impostazioni sito, Accesso \
                      alla rete locale, Consenti. La pagina poi si connette da sola.",
    network_refused_phone: "Questo browser non permette alla pagina di raggiungere i \
                            dispositivi della tua rete. Apri la pagina del computer con il \
                            pulsante qui sotto, che non richiede autorizzazioni; oppure \
                            consentilo qui: apri il menu del browser (⋮), Impostazioni, \
                            Impostazioni sito, Accesso alla rete locale, e consenti questo \
                            sito. La pagina poi si connette da sola.",
    network_ask: "Il browser chiede se questa pagina può raggiungere i dispositivi della tua \
                  rete: tocca Consenti e la pagina si connette da sola. Se non compare nessuna \
                  domanda, apri la pagina del computer.",
    open_computer: "Apri la pagina del computer",
    failed: "Connessione non riuscita",
    scan: "Inquadra il codice QR mostrato dal computer per collegarti.",
    stopped: "Il computer ha smesso di condividere lo schermo.",
    preparing: "Preparazione…",
    replaced: "Un altro dispositivo ha preso questo schermo.",
    take_back: "Riprendilo",
    replaced_by_tab: "Vitral è aperto in un’altra scheda di questo browser.",
    use_here: "Usalo qui",
    unpaired: "Associazione non completata: il codice non è stato digitato in tempo, era \
               errato, o un altro dispositivo ha chiesto di associarsi.",
    new_code: "Mostra un nuovo codice",
    ended: "Disconnesso.",
    lost: "Connessione al computer persa.",
    not_found: "Non trovo il computer. Controlla che Vitral stia ancora condividendo e che entrambi siano sulla stessa rete Wi-Fi.",
    connect_again: "Riconnetti",
};
