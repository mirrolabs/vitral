// SPDX-License-Identifier: CC-BY-4.0
import type { DevCopy } from './types';

const en: DevCopy = {
  licensing: {
    free: 'Free and open source under AGPL-3.0.',
    commercial: 'Commercial licence:',
  },
  dev: {
    kicker: 'For developers and AI agents',
    title: 'A low-latency remote display for the browser.',
    dim: 'Written in Rust.',
    lead: 'Open source crates and an open protocol to build apps and AI agents on.',
    items: [
      { title: 'WebAssembly receiver', desc: 'Rust in the browser, drawing on a canvas over WebSocket or WebTransport.' },
      { title: 'Pixel-exact text', desc: 'Sent lossless, readable by people and by vision models.' },
      { title: 'Only what changes', desc: 'Only changed regions travel; video only where something moves.' },
      { title: 'Input', desc: 'Pointer, keys, scrolling and touch go back to the computer.' },
      { title: 'Open protocol', desc: 'spec/protocol-v0.md, under CC-BY-4.0.' },
      { title: 'Embeddable crates', desc: 'vitral-engine, vitral-proto, vitral-receiver-core, vitral-web.' },
    ],
    docs: 'Documentation',
  },
};

export default en;
