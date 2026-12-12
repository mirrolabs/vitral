// SPDX-License-Identifier: CC-BY-4.0
import type { DevCopy } from './types';

const nl: DevCopy = {
  licensing: {
    free: 'Gratis en open source onder de AGPL-3.0.',
    commercial: 'Commerciële licentie:',
  },
  dev: {
    kicker: 'Voor ontwikkelaars en AI-agents',
    title: 'Een remote display met lage latentie voor de browser.',
    dim: 'Geschreven in Rust.',
    lead: 'Open crates en een open protocol om apps en AI-agents op te bouwen.',
    items: [
      { title: 'WebAssembly-ontvanger', desc: 'Rust in de browser, tekent op een canvas via WebSocket of WebTransport.' },
      { title: 'Pixelexacte tekst', desc: 'Verliesvrij verzonden, leesbaar voor mensen en beeldmodellen.' },
      { title: 'Alleen wat verandert', desc: 'Alleen gewijzigde gebieden; video alleen waar iets beweegt.' },
      { title: 'Invoer', desc: 'Aanwijzer, toetsen, scrollen en aanraking gaan terug naar de computer.' },
      { title: 'Open protocol', desc: 'spec/protocol-v0.md, onder CC-BY-4.0.' },
      { title: 'Inbouwbare crates', desc: 'vitral-engine, vitral-proto, vitral-receiver-core, vitral-web.' },
    ],
    docs: 'Documentatie',
  },
};

export default nl;
