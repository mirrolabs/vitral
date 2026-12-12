// SPDX-License-Identifier: CC-BY-4.0
import type { DevCopy } from './types';

const zh: DevCopy = {
  licensing: {
    free: '基于 AGPL-3.0 免费开源。',
    commercial: '商业许可：',
  },
  dev: {
    kicker: '面向开发者和 AI 智能体',
    title: '面向浏览器的低延迟远程显示。',
    dim: '用 Rust 编写。',
    lead: '开放的 crate 和协议，可用来构建应用和 AI 智能体。',
    items: [
      { title: 'WebAssembly 接收端', desc: '在浏览器中运行的 Rust，通过 WebSocket 或 WebTransport 绘制到 canvas。' },
      { title: '像素级精确的文字', desc: '无损传输，人和视觉模型都能读清。' },
      { title: '只传变化的部分', desc: '只传变化的区域；只在画面运动处使用视频。' },
      { title: '输入', desc: '指针、按键、滚动和触摸回传到电脑。' },
      { title: '开放协议', desc: 'spec/protocol-v0.md，采用 CC-BY-4.0。' },
      { title: '可嵌入的 crate', desc: 'vitral-engine, vitral-proto, vitral-receiver-core, vitral-web.' },
    ],
    docs: '文档',
  },
};

export default zh;
