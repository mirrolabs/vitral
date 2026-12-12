// SPDX-License-Identifier: CC-BY-4.0
import type { DevCopy } from './types';

const de: DevCopy = {
  licensing: {
    free: 'Kostenlos und Open Source unter der AGPL-3.0.',
    commercial: 'Kommerzielle Lizenz:',
  },
  dev: {
    kicker: 'Für Entwickler und KI-Agenten',
    title: 'Eine Remote-Anzeige mit niedriger Latenz für den Browser.',
    dim: 'Geschrieben in Rust.',
    lead: 'Offene Crates und ein offenes Protokoll, um Apps und KI-Agenten darauf zu bauen.',
    items: [
      { title: 'WebAssembly-Empfänger', desc: 'Rust im Browser, zeichnet auf ein Canvas, über WebSocket oder WebTransport.' },
      { title: 'Pixelgenauer Text', desc: 'Verlustfrei übertragen, lesbar für Menschen und Bildmodelle.' },
      { title: 'Nur was sich ändert', desc: 'Nur geänderte Bereiche; Video nur, wo sich etwas bewegt.' },
      { title: 'Eingabe', desc: 'Zeiger, Tasten, Scrollen und Touch gehen zurück an den Computer.' },
      { title: 'Offenes Protokoll', desc: 'spec/protocol-v0.md, unter CC-BY-4.0.' },
      { title: 'Einbettbare Crates', desc: 'vitral-engine, vitral-proto, vitral-receiver-core, vitral-web.' },
    ],
    docs: 'Dokumentation',
  },
};

export default de;
