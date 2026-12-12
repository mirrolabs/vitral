// SPDX-License-Identifier: CC-BY-4.0
import type { DevCopy } from './types';

const ru: DevCopy = {
  licensing: {
    free: 'Бесплатно и с открытым кодом под AGPL-3.0.',
    commercial: 'Коммерческая лицензия:',
  },
  dev: {
    kicker: 'Для разработчиков и ИИ-агентов',
    title: 'Удалённый дисплей с низкой задержкой для браузера.',
    dim: 'Написан на Rust.',
    lead: 'Открытые crates и протокол для приложений и ИИ-агентов.',
    items: [
      { title: 'Приёмник на WebAssembly', desc: 'Rust в браузере: рисует на canvas через WebSocket или WebTransport.' },
      { title: 'Текст точно до пикселя', desc: 'Передаётся без потерь, читается людьми и моделями зрения.' },
      { title: 'Только то, что меняется', desc: 'Только изменённые области; видео — только там, где есть движение.' },
      { title: 'Ввод', desc: 'Указатель, клавиши, прокрутка и касания возвращаются на компьютер.' },
      { title: 'Открытый протокол', desc: 'spec/protocol-v0.md, под CC-BY-4.0.' },
      { title: 'Встраиваемые crates', desc: 'vitral-engine, vitral-proto, vitral-receiver-core, vitral-web.' },
    ],
    docs: 'Документация',
  },
};

export default ru;
