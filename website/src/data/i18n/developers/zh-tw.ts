// SPDX-License-Identifier: CC-BY-4.0
import type { DevCopy } from './types';

const zhTw: DevCopy = {
  licensing: {
    free: '採用 AGPL-3.0，免費開源。',
    commercial: '商業授權：',
  },
  dev: {
    kicker: '給開發者與 AI 代理',
    title: '為瀏覽器打造的低延遲遠端顯示。',
    dim: '以 Rust 撰寫。',
    lead: '開放的 crate 與協定，可用來打造應用程式與 AI 代理。',
    items: [
      { title: 'WebAssembly 接收端', desc: '在瀏覽器中執行的 Rust，透過 WebSocket 或 WebTransport 繪製到 canvas。' },
      { title: '像素級精確的文字', desc: '無損傳輸，人與視覺模型都能看清。' },
      { title: '只傳變動的部分', desc: '只傳變動的區域；只在畫面移動處使用視訊。' },
      { title: '輸入', desc: '指標、按鍵、捲動與觸控回傳到電腦。' },
      { title: '開放協定', desc: 'spec/protocol-v0.md，採用 CC-BY-4.0。' },
      { title: '可嵌入的 crate', desc: 'vitral-engine, vitral-proto, vitral-receiver-core, vitral-web.' },
    ],
    docs: '文件',
  },
};

export default zhTw;
