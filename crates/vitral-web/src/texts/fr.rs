// SPDX-License-Identifier: AGPL-3.0-only
//! What the page says in French.

use super::Texts;

pub const FR: Texts = Texts {
    waiting: "Connexion…",
    code_hint: "Saisissez ce code sur l’ordinateur",
    disconnected: "Reconnexion…",
    unreached: "Reconnexion…",
    network_refused: "Ce navigateur empêche la page d’accéder aux appareils de votre réseau. \
                      Ouvrez la page de l’ordinateur lui-même avec le bouton ci-dessous, qui \
                      ne demande aucune autorisation ; ou autorisez l’accès ici : cliquez sur \
                      l’icône à gauche de l’adresse, puis Paramètres des sites, Accès au \
                      réseau local, Autoriser. La page se connecte alors toute seule.",
    network_refused_phone: "Ce navigateur empêche la page d’accéder aux appareils de votre \
                            réseau. Ouvrez la page de l’ordinateur lui-même avec le bouton \
                            ci-dessous, qui ne demande aucune autorisation ; ou autorisez \
                            l’accès ici : ouvrez le menu du navigateur (⋮), Paramètres, \
                            Paramètres des sites, Accès au réseau local, et autorisez ce \
                            site. La page se connecte alors toute seule.",
    network_ask: "Le navigateur demande si cette page peut accéder aux appareils de votre \
                  réseau : appuyez sur Autoriser, et la page se connecte toute seule. Si \
                  aucune question n’apparaît, ouvrez la page de l’ordinateur.",
    open_computer: "Ouvrir la page de l’ordinateur",
    failed: "La connexion a échoué",
    scan: "Scannez le code QR affiché par l’ordinateur pour vous y connecter.",
    stopped: "L’ordinateur a arrêté de partager son écran.",
    preparing: "Préparation…",
    replaced: "Un autre appareil a pris cet écran.",
    take_back: "Le reprendre",
    replaced_by_tab: "Vitral est ouvert dans un autre onglet de ce navigateur.",
    use_here: "L’utiliser ici",
    unpaired: "L’association n’a pas abouti : le code n’a pas été saisi à temps, était \
               incorrect, ou un autre appareil a demandé à s’associer.",
    new_code: "Afficher un nouveau code",
    ended: "Déconnecté.",
    lost: "Connexion à l’ordinateur perdue.",
    not_found: "Ordinateur introuvable. Vérifiez que Vitral partage toujours l’écran et que les deux appareils sont sur le même Wi-Fi.",
    connect_again: "Se reconnecter",
};
