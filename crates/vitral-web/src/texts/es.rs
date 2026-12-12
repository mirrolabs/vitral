// SPDX-License-Identifier: AGPL-3.0-only
//! What the page says in Spanish.

use super::Texts;

pub const ES: Texts = Texts {
    waiting: "Conectando…",
    code_hint: "Escribe este código en el computador",
    disconnected: "Reconectando…",
    unreached: "Reconectando…",
    network_refused: "Este navegador no deja que la página llegue a los dispositivos de tu \
                      red. Abre la página del computador con el botón de abajo, que no \
                      necesita permiso; o permítelo aquí: haz clic en el ícono a la \
                      izquierda de la dirección, luego Configuración del sitio, Acceso a la \
                      red local, Permitir. La página se conecta sola.",
    network_refused_phone: "Este navegador no deja que la página llegue a los dispositivos \
                            de tu red. Abre la página del computador con el botón de abajo, \
                            que no necesita permiso; o permítelo aquí: abre el menú del \
                            navegador (⋮), Configuración, Configuración de sitios, Acceso a \
                            la red local, y permite este sitio. La página se conecta sola.",
    network_ask: "El navegador está preguntando si esta página puede llegar a los \
                  dispositivos de tu red: toca Permitir y la página se conecta sola. Si no aparece la pregunta, \
                  abre la página del computador.",
    open_computer: "Abrir la página del computador",
    failed: "La conexión falló",
    scan: "Escanea el código QR que muestra el computador para conectarte a él.",
    stopped: "El computador dejó de compartir su pantalla.",
    preparing: "Preparando…",
    replaced: "Otro dispositivo tomó esta pantalla.",
    take_back: "Volver a tomarla",
    replaced_by_tab: "Vitral está abierto en otra pestaña de este navegador.",
    use_here: "Usarlo aquí",
    unpaired: "No se completó el emparejamiento: el código no se escribió a tiempo, \
               era incorrecto, u otro dispositivo pidió emparejarse.",
    new_code: "Mostrar un código nuevo",
    ended: "Desconectado.",
    lost: "Sin conexión con el computador.",
    not_found: "No encuentro el computador. Revisa que Vitral siga compartiendo y que los dos estén en el mismo Wi-Fi.",
    connect_again: "Conectar de nuevo",
};
