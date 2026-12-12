// SPDX-License-Identifier: CC-BY-4.0
import type { DevCopy } from './types';

const es: DevCopy = {
  licensing: {
    free: 'Gratis y de código abierto bajo la AGPL-3.0.',
    commercial: 'Licencia comercial:',
  },
  dev: {
    kicker: 'Para desarrolladores y agentes de IA',
    title: 'Una pantalla remota de baja latencia para el navegador.',
    dim: 'Escrita en Rust.',
    lead: 'Crates y un protocolo abiertos sobre los que construir apps y agentes de IA.',
    items: [
      { title: 'Receptor WebAssembly', desc: 'Rust en el navegador, que dibuja en un canvas por WebSocket o WebTransport.' },
      { title: 'Texto exacto al píxel', desc: 'Llega sin pérdida, legible para personas y modelos de visión.' },
      { title: 'Solo lo que cambia', desc: 'Solo viajan las regiones que cambian; video solo donde algo se mueve.' },
      { title: 'Entrada', desc: 'Puntero, teclado, scroll y toques vuelven al computador.' },
      { title: 'Protocolo abierto', desc: 'spec/protocol-v0.md, bajo CC-BY-4.0.' },
      { title: 'Crates integrables', desc: 'vitral-engine, vitral-proto, vitral-receiver-core, vitral-web.' },
    ],
    docs: 'Documentación',
  },
};

export default es;
