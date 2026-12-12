// SPDX-License-Identifier: CC-BY-4.0
import type { DevCopy } from './types';

const vi: DevCopy = {
  licensing: {
    free: 'Miễn phí và mã nguồn mở theo giấy phép AGPL-3.0.',
    commercial: 'Giấy phép thương mại:',
  },
  dev: {
    kicker: 'Cho nhà phát triển và tác tử AI',
    title: 'Màn hình từ xa độ trễ thấp cho trình duyệt.',
    dim: 'Viết bằng Rust.',
    lead: 'Các crate và giao thức mở để xây dựng ứng dụng và tác tử AI.',
    items: [
      { title: 'Bộ nhận WebAssembly', desc: 'Rust trong trình duyệt, vẽ lên canvas qua WebSocket hoặc WebTransport.' },
      { title: 'Chữ chính xác đến từng điểm ảnh', desc: 'Truyền không mất dữ liệu, người và mô hình thị giác đều đọc được.' },
      { title: 'Chỉ phần thay đổi', desc: 'Chỉ gửi vùng thay đổi; chỉ dùng video ở nơi có chuyển động.' },
      { title: 'Nhập liệu', desc: 'Con trỏ, phím, cuộn và chạm được gửi về máy tính.' },
      { title: 'Giao thức mở', desc: 'spec/protocol-v0.md, theo giấy phép CC-BY-4.0.' },
      { title: 'Crate có thể nhúng', desc: 'vitral-engine, vitral-proto, vitral-receiver-core, vitral-web.' },
    ],
    docs: 'Tài liệu',
  },
};

export default vi;
