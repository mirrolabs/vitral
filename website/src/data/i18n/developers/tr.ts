// SPDX-License-Identifier: CC-BY-4.0
import type { DevCopy } from './types';

const tr: DevCopy = {
  licensing: {
    free: 'AGPL-3.0 ile ücretsiz ve açık kaynak.',
    commercial: 'Ticari lisans:',
  },
  dev: {
    kicker: 'Geliştiriciler ve yapay zekâ ajanları için',
    title: 'Tarayıcı için düşük gecikmeli uzak ekran.',
    dim: 'Rust ile yazıldı.',
    lead: 'Uygulamalar ve yapay zekâ ajanları için açık crate’ler ve açık protokol.',
    items: [
      { title: 'WebAssembly alıcısı', desc: 'Tarayıcıda Rust; WebSocket veya WebTransport üzerinden canvas’a çizer.' },
      { title: 'Piksel piksel metin', desc: 'Kayıpsız iletilir; insanlar ve görüntü modelleri okuyabilir.' },
      { title: 'Yalnızca değişen', desc: 'Yalnızca değişen bölgeler gider; video yalnızca hareket olan yerde.' },
      { title: 'Girdi', desc: 'İşaretçi, tuşlar, kaydırma ve dokunma bilgisayara geri gider.' },
      { title: 'Açık protokol', desc: 'spec/protocol-v0.md, CC-BY-4.0 lisansıyla.' },
      { title: 'Gömülebilir crate’ler', desc: 'vitral-engine, vitral-proto, vitral-receiver-core, vitral-web.' },
    ],
    docs: 'Belgeler',
  },
};

export default tr;
