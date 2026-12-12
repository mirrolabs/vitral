// SPDX-License-Identifier: CC-BY-4.0
import type { DevCopy } from './types';

const uk: DevCopy = {
  licensing: {
    free: 'Безкоштовно і з відкритим кодом під AGPL-3.0.',
    commercial: 'Комерційна ліцензія:',
  },
  dev: {
    kicker: 'Для розробників і ШІ-агентів',
    title: 'Віддалений дисплей із низькою затримкою для браузера.',
    dim: 'Написаний на Rust.',
    lead: 'Відкриті crates і протокол для застосунків та ШІ-агентів.',
    items: [
      { title: 'Приймач на WebAssembly', desc: 'Rust у браузері: малює на canvas через WebSocket або WebTransport.' },
      { title: 'Текст точно до пікселя', desc: 'Передається без втрат, читається людьми й моделями зору.' },
      { title: 'Лише те, що змінюється', desc: 'Лише змінені області; відео — лише там, де є рух.' },
      { title: 'Введення', desc: 'Вказівник, клавіші, прокручування й дотики повертаються на комп’ютер.' },
      { title: 'Відкритий протокол', desc: 'spec/protocol-v0.md, під CC-BY-4.0.' },
      { title: 'Вбудовувані crates', desc: 'vitral-engine, vitral-proto, vitral-receiver-core, vitral-web.' },
    ],
    docs: 'Документація',
  },
};

export default uk;
