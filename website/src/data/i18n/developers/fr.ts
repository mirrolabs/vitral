// SPDX-License-Identifier: CC-BY-4.0
import type { DevCopy } from './types';

const fr: DevCopy = {
  licensing: {
    free: 'Gratuit et libre, sous licence AGPL-3.0.',
    commercial: 'Licence commerciale :',
  },
  dev: {
    kicker: 'Pour les développeurs et les agents d’IA',
    title: 'Un affichage distant à faible latence pour le navigateur.',
    dim: 'Écrit en Rust.',
    lead: 'Des crates et un protocole ouverts pour bâtir des applications et des agents d’IA.',
    items: [
      { title: 'Récepteur WebAssembly', desc: 'Rust dans le navigateur, qui dessine sur un canvas via WebSocket ou WebTransport.' },
      { title: 'Texte exact au pixel', desc: 'Transmis sans perte, lisible par les humains et les modèles de vision.' },
      { title: 'Seulement ce qui change', desc: 'Seules les zones modifiées voyagent ; la vidéo seulement là où ça bouge.' },
      { title: 'Entrées', desc: 'Pointeur, clavier, défilement et toucher reviennent à l’ordinateur.' },
      { title: 'Protocole ouvert', desc: 'spec/protocol-v0.md, sous CC-BY-4.0.' },
      { title: 'Crates intégrables', desc: 'vitral-engine, vitral-proto, vitral-receiver-core, vitral-web.' },
    ],
    docs: 'Documentation',
  },
};

export default fr;
