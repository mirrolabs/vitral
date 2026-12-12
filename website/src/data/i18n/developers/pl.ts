// SPDX-License-Identifier: CC-BY-4.0
import type { DevCopy } from './types';

const pl: DevCopy = {
  licensing: {
    free: 'Darmowy i otwartoźródłowy na licencji AGPL-3.0.',
    commercial: 'Licencja komercyjna:',
  },
  dev: {
    kicker: 'Dla programistów i agentów AI',
    title: 'Zdalny ekran o niskich opóźnieniach dla przeglądarki.',
    dim: 'Napisany w Rust.',
    lead: 'Otwarte crate’y i protokół, na których zbudujesz aplikacje i agentów AI.',
    items: [
      { title: 'Odbiornik WebAssembly', desc: 'Rust w przeglądarce, rysuje na canvasie przez WebSocket lub WebTransport.' },
      { title: 'Tekst co do piksela', desc: 'Przesyłany bezstratnie, czytelny dla ludzi i modeli wizyjnych.' },
      { title: 'Tylko to, co się zmienia', desc: 'Tylko zmienione obszary; wideo tylko tam, gdzie coś się rusza.' },
      { title: 'Wejście', desc: 'Wskaźnik, klawisze, przewijanie i dotyk wracają do komputera.' },
      { title: 'Otwarty protokół', desc: 'spec/protocol-v0.md, na licencji CC-BY-4.0.' },
      { title: 'Crate’y do osadzenia', desc: 'vitral-engine, vitral-proto, vitral-receiver-core, vitral-web.' },
    ],
    docs: 'Dokumentacja',
  },
};

export default pl;
