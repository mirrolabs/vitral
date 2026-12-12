// SPDX-License-Identifier: CC-BY-4.0
import type { DevCopy } from './types';

const it: DevCopy = {
  licensing: {
    free: 'Gratuito e open source con licenza AGPL-3.0.',
    commercial: 'Licenza commerciale:',
  },
  dev: {
    kicker: 'Per sviluppatori e agenti IA',
    title: 'Un display remoto a bassa latenza per il browser.',
    dim: 'Scritto in Rust.',
    lead: 'Crate e un protocollo aperti su cui costruire app e agenti IA.',
    items: [
      { title: 'Ricevitore WebAssembly', desc: 'Rust nel browser, che disegna su un canvas via WebSocket o WebTransport.' },
      { title: 'Testo esatto al pixel', desc: 'Arriva senza perdite, leggibile da persone e modelli di visione.' },
      { title: 'Solo ciò che cambia', desc: 'Viaggiano solo le aree che cambiano; video solo dove qualcosa si muove.' },
      { title: 'Input', desc: 'Puntatore, tasti, scorrimento e tocco tornano al computer.' },
      { title: 'Protocollo aperto', desc: 'spec/protocol-v0.md, con licenza CC-BY-4.0.' },
      { title: 'Crate integrabili', desc: 'vitral-engine, vitral-proto, vitral-receiver-core, vitral-web.' },
    ],
    docs: 'Documentazione',
  },
};

export default it;
