// SPDX-License-Identifier: AGPL-3.0-only
//! What the page says in Portuguese, as spoken in Brazil.

use super::Texts;

pub const PT: Texts = Texts {
    waiting: "Conectando…",
    code_hint: "Digite este código no computador",
    disconnected: "Reconectando…",
    unreached: "Reconectando…",
    network_refused: "Este navegador não deixa a página acessar os dispositivos da sua rede. \
                      Abra a página do próprio computador com o botão abaixo, que não precisa \
                      de permissão; ou permita aqui: clique no ícone à esquerda do endereço, \
                      depois em Configurações do site, Acesso à rede local, Permitir. A página \
                      então se conecta sozinha.",
    network_refused_phone: "Este navegador não deixa a página acessar os dispositivos da sua \
                            rede. Abra a página do próprio computador com o botão abaixo, que \
                            não precisa de permissão; ou permita aqui: abra o menu do \
                            navegador (⋮), Configurações, Configurações do site, Acesso à rede \
                            local, e permita este site. A página então se conecta sozinha.",
    network_ask: "O navegador está perguntando se esta página pode acessar os dispositivos da \
                  sua rede: toque em Permitir e a página se conecta sozinha. Se nenhuma \
                  pergunta aparecer, abra a página do computador.",
    open_computer: "Abrir a página do computador",
    failed: "A conexão falhou",
    scan: "Escaneie o QR code que o computador mostra para se conectar a ele.",
    stopped: "O computador parou de compartilhar a tela.",
    preparing: "Preparando…",
    replaced: "Outro dispositivo assumiu esta tela.",
    take_back: "Retomar",
    replaced_by_tab: "O Vitral está aberto em outra aba deste navegador.",
    use_here: "Usar aqui",
    unpaired: "O pareamento não foi concluído: o código não foi digitado a tempo, estava \
               errado, ou outro dispositivo pediu para parear.",
    new_code: "Mostrar um novo código",
    ended: "Desconectado.",
    lost: "A conexão com o computador caiu.",
    not_found: "Não encontro o computador. Confira se o Vitral continua compartilhando e se os dois estão no mesmo Wi-Fi.",
    connect_again: "Conectar de novo",
};
