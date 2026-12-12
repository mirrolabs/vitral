// SPDX-License-Identifier: CC-BY-4.0
import type { DevCopy } from './types';

const ja: DevCopy = {
  licensing: {
    free: 'AGPL-3.0 の無料オープンソース。',
    commercial: '商用ライセンス：',
  },
  dev: {
    kicker: '開発者と AI エージェントのために',
    title: 'ブラウザ向けの低遅延リモートディスプレイ。',
    dim: 'Rust で書かれています。',
    lead: 'アプリや AI エージェントを作るための、オープンな crate とプロトコル。',
    items: [
      { title: 'WebAssembly レシーバー', desc: 'ブラウザで動く Rust。WebSocket か WebTransport で canvas に描画します。' },
      { title: 'ピクセル単位で正確な文字', desc: 'ロスレスで届き、人にも画像認識モデルにも読めます。' },
      { title: '変わった部分だけ', desc: '変わった領域だけを送り、動く部分だけを動画にします。' },
      { title: '入力', desc: 'ポインター、キー、スクロール、タッチを PC に返します。' },
      { title: 'オープンなプロトコル', desc: 'spec/protocol-v0.md、CC-BY-4.0。' },
      { title: '組み込める crate', desc: 'vitral-engine, vitral-proto, vitral-receiver-core, vitral-web.' },
    ],
    docs: 'ドキュメント',
  },
};

export default ja;
