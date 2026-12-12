// SPDX-License-Identifier: AGPL-3.0-only
//! What the page says in English, its fallback.

use super::Texts;

pub const EN: Texts = Texts {
    waiting: "Connecting…",
    code_hint: "Type this code on the computer",
    disconnected: "Reconnecting…",
    unreached: "Reconnecting…",
    network_refused: "This browser does not let the page reach devices on your network. \
                      Open the computer's own page with the button below, which needs no \
                      permission; or allow it here: click the icon left of the address, \
                      then Site settings, Local network access, Allow. The page then \
                      connects by itself.",
    network_refused_phone: "This browser does not let the page reach devices on your \
                            network. Open the computer's own page with the button below, \
                            which needs no permission; or allow it here: open the \
                            browser's menu (⋮), Settings, Site settings, Local network \
                            access, and allow this site. The page then connects by itself.",
    network_ask: "The browser is asking whether this page may reach devices on your \
                  network: tap Allow, and the page connects by itself. If no question appears, \
                  open the computer's own page.",
    open_computer: "Open the computer's page",
    failed: "The connection failed",
    scan: "Scan the QR code the computer shows to connect to it.",
    stopped: "The computer stopped sharing its screen.",
    preparing: "Preparing…",
    replaced: "Another device took this screen.",
    take_back: "Take it back",
    replaced_by_tab: "Vitral is open in another tab of this browser.",
    use_here: "Use it here",
    unpaired: "Pairing was not completed: the code was not typed in time, was \
               wrong, or another device asked to pair.",
    new_code: "Show a new code",
    ended: "Disconnected.",
    lost: "Lost connection to the computer.",
    not_found: "Can't find the computer. Check that Vitral is still sharing, and that both are on the same Wi-Fi.",
    connect_again: "Connect again",
};
