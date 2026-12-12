// SPDX-License-Identifier: CC-BY-4.0
import type { DevCopy } from './types';

const pt: DevCopy = {
  licensing: {
    free: 'Gratuito e de código aberto sob a AGPL-3.0.',
    commercial: 'Licença comercial:',
  },
  dev: {
    kicker: 'Para desenvolvedores e agentes de IA',
    title: 'Uma tela remota de baixa latência para o navegador.',
    dim: 'Escrita em Rust.',
    lead: 'Crates e um protocolo abertos para construir apps e agentes de IA.',
    items: [
      { title: 'Receptor WebAssembly', desc: 'Rust no navegador, desenhando num canvas via WebSocket ou WebTransport.' },
      { title: 'Texto exato ao pixel', desc: 'Chega sem perdas, legível por pessoas e modelos de visão.' },
      { title: 'Só o que muda', desc: 'Só as regiões que mudam viajam; vídeo só onde algo se move.' },
      { title: 'Entrada', desc: 'Ponteiro, teclado, rolagem e toque voltam ao computador.' },
      { title: 'Protocolo aberto', desc: 'spec/protocol-v0.md, sob CC-BY-4.0.' },
      { title: 'Crates incorporáveis', desc: 'vitral-engine, vitral-proto, vitral-receiver-core, vitral-web.' },
    ],
    docs: 'Documentação',
  },
};

export default pt;
