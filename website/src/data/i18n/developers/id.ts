// SPDX-License-Identifier: CC-BY-4.0
import type { DevCopy } from './types';

const id: DevCopy = {
  licensing: {
    free: 'Gratis dan open source dengan lisensi AGPL-3.0.',
    commercial: 'Lisensi komersial:',
  },
  dev: {
    kicker: 'Untuk developer dan agen AI',
    title: 'Tampilan jarak jauh berlatensi rendah untuk browser.',
    dim: 'Ditulis dengan Rust.',
    lead: 'Crate dan protokol terbuka untuk membangun aplikasi dan agen AI.',
    items: [
      { title: 'Penerima WebAssembly', desc: 'Rust di browser, menggambar di canvas lewat WebSocket atau WebTransport.' },
      { title: 'Teks tepat per piksel', desc: 'Dikirim tanpa kehilangan, terbaca oleh manusia dan model visi.' },
      { title: 'Hanya yang berubah', desc: 'Hanya area yang berubah; video hanya di bagian yang bergerak.' },
      { title: 'Input', desc: 'Pointer, tombol, gulir, dan sentuhan kembali ke komputer.' },
      { title: 'Protokol terbuka', desc: 'spec/protocol-v0.md, dengan lisensi CC-BY-4.0.' },
      { title: 'Crate yang bisa disematkan', desc: 'vitral-engine, vitral-proto, vitral-receiver-core, vitral-web.' },
    ],
    docs: 'Dokumentasi',
  },
};

export default id;
