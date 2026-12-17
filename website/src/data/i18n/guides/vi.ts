// SPDX-License-Identifier: CC-BY-4.0
import type { GuidesCopy } from '../../guides';

const vi: GuidesCopy = {
  kicker: 'Hướng dẫn',
  title: 'Hướng dẫn từng bước.',
  steps: 'Các bước',
  faq: 'Câu hỏi',
  more: 'Hướng dẫn khác',
  download: 'Tải Vitral',
  home: 'Vitral',
  windows: {
    nav: 'Màn hình phụ trên Windows',
    title: 'Máy tính bảng làm màn hình phụ Windows 10, 11 — Vitral',
    description:
      'Cách dùng máy tính bảng, điện thoại hoặc iPad làm màn hình phụ trên Windows 10 và 11 qua Wi-Fi hoặc USB-C: cài Vitral, quét mã QR, mở rộng màn hình.',
    h1: 'Dùng máy tính bảng hoặc điện thoại làm màn hình phụ trên Windows',
    lead: 'Vitral thêm máy tính bảng, điện thoại, iPad hoặc laptop vào PC Windows 10 hoặc 11 thành một màn hình nữa, qua Wi-Fi hoặc cáp USB-C. Thiết bị chỉ cần trình duyệt: không cài gì trên đó.',
    steps: [
      { title: 'Cài Vitral trên PC', text: 'Chạy trình cài đặt một lệnh trong PowerShell, hoặc tải tệp .zip, giải nén rồi mở vitral.exe. Trình cài đặt không cần quyền quản trị. Mở rộng màn hình và mở tường lửa cần quyền quản trị một lần.' },
      { title: 'Cho phép nếu Windows cảnh báo', text: 'Bản beta này chưa được ký. Nếu Windows hiện “Windows đã bảo vệ PC của bạn”, hãy bấm “Thêm thông tin”, rồi “Vẫn chạy”.' },
      { title: 'Kết nối thiết bị', text: 'Cho máy tính bảng hoặc điện thoại vào cùng mạng Wi-Fi với PC, hoặc nối bằng cáp USB-C.' },
      { title: 'Quét mã QR', text: 'Trong Vitral, chọn mở rộng hoặc phản chiếu màn hình, rồi quét mã QR bằng thiết bị. Màn hình mở trong trình duyệt của nó.' },
      { title: 'Dùng như màn hình', text: 'Windows thấy thêm một màn hình: kéo cửa sổ sang, chạm và gõ trên thiết bị. Thêm thiết bị khác theo cách tương tự.' },
    ],
    faq: [
      { q: 'Có chạy trên Windows 10 không?', a: 'Có. Vitral chạy trên Windows 10 và Windows 11 trên PC x86-64, và máy tính bảng hoặc điện thoại làm màn hình phụ được trên cả hai.' },
      { q: 'Trên Windows có thể thêm bao nhiêu màn hình?', a: 'Với Vitral, nhiều thiết bị có thể cùng lúc làm màn hình của một PC Windows, mỗi thiết bị là một màn hình riêng. Bao nhiêu màn hình chạy mượt tùy vào máy tính và Wi-Fi.' },
      { q: 'Vì sao Windows cảnh báo khi mở Vitral?', a: 'Bản beta này của Vitral chưa được ký, nên Windows không nhận ra nhà phát hành. Mã nguồn mở và mỗi bản tải về đều kiểm tra được bằng SHA-256 đã công bố.' },
    ],
  },
  linux: {
    nav: 'Màn hình phụ trên Linux',
    title: 'Màn hình phụ cho Linux: GNOME, KDE Plasma, Sway, Hyprland',
    description:
      'Dùng máy tính bảng, điện thoại hoặc laptop làm màn hình phụ cho Linux (GNOME, KDE Plasma, Sway, Hyprland) qua Wi-Fi hoặc USB-C. Miễn phí, mã nguồn mở.',
    h1: 'Máy tính bảng hoặc điện thoại làm màn hình phụ trên Linux',
    lead: 'Vitral thêm máy tính bảng, điện thoại hoặc laptop làm một màn hình nữa của desktop Linux với GNOME, KDE Plasma, Sway, Hyprland hoặc Raspberry Pi OS. Nó chạy trong không gian người dùng: không cần mô-đun nhân, không cần root.',
    steps: [
      { title: 'Cài Vitral', text: 'Chạy trình cài đặt một lệnh trong terminal, hoặc tải tệp .tar.gz, giải nén rồi chạy vitral. Chỉ cài cho người dùng của bạn.' },
      { title: 'Kiểm tra desktop', text: 'Hỗ trợ GNOME, KDE Plasma, Sway và Hyprland trên PC x86-64, và Raspberry Pi OS trên Raspberry Pi 4 hoặc 5.' },
      { title: 'Kết nối thiết bị', text: 'Cho máy tính bảng hoặc điện thoại vào cùng mạng Wi-Fi với máy tính, hoặc nối bằng cáp USB-C.' },
      { title: 'Quét mã QR', text: 'Mở Vitral, chọn mở rộng hoặc phản chiếu, rồi quét mã QR bằng thiết bị. Màn hình mở trong trình duyệt của nó.' },
      { title: 'Chuyển cửa sổ sang', text: 'Thiết bị là một màn hình nữa của desktop: chuyển cửa sổ sang như với bất kỳ màn hình nào, chạm và gõ trên đó.' },
    ],
    faq: [
      { q: 'Vitral có chạy trên Wayland không?', a: 'Có. Vitral chạy trên GNOME, KDE Plasma, Sway và Hyprland với Wayland: trên GNOME nó ghi màn hình qua PipeWire, trên Sway và Hyprland qua screencopy.' },
      { q: 'Có cần root hay mô-đun nhân không?', a: 'Không. Vitral chỉ chạy trong không gian người dùng, không có mô-đun nhân và không cần root; trình cài đặt đặt nó trong thư mục của chính người dùng bạn.' },
      { q: 'Raspberry Pi có thể làm máy tính hoặc màn hình không?', a: 'Cả hai. Raspberry Pi 4 hoặc 5 chạy Raspberry Pi OS có thể chia sẻ desktop của nó bằng Vitral, và Raspberry Pi có Chromium có thể làm màn hình của máy tính khác.' },
    ],
  },
  wireless: {
    nav: 'Màn hình phụ không dây',
    title: 'Màn hình phụ không dây qua Wi-Fi hoặc USB-C — Vitral',
    description:
      'Mở rộng hoặc phản chiếu màn hình PC sang máy tính bảng, điện thoại qua Wi-Fi, hoặc USB-C cho kết nối ổn định hơn. Mã hóa, miễn phí, không cần cài.',
    h1: 'Màn hình phụ không dây qua Wi-Fi',
    lead: 'Vitral mở rộng hoặc phản chiếu màn hình của PC Windows hoặc Linux sang máy tính bảng, điện thoại hoặc laptop qua mạng Wi-Fi nội bộ, không cần dây và không cài gì trên thiết bị. Cáp USB-C là một lựa chọn cho kết nối ổn định hơn.',
    steps: [
      { title: 'Cài Vitral trên PC', text: 'Trên Windows 10 hoặc 11, hoặc Linux với GNOME, KDE Plasma, Sway hoặc Hyprland, bằng trình cài đặt một lệnh hoặc bản tải về.' },
      { title: 'Dùng cùng Wi-Fi', text: 'Kết nối PC và thiết bị vào cùng một mạng nội bộ. Màn hình truyền trực tiếp giữa hai bên, được mã hóa, không bao giờ qua máy chủ.' },
      { title: 'Quét mã QR', text: 'Dùng thiết bị quét mã QR mà Vitral hiển thị. Trình duyệt của nó mở màn hình, mở rộng hoặc phản chiếu.' },
      { title: 'Nghe và chạm', text: 'Âm thanh của PC phát trên thiết bị, và bạn có thể chạm, cuộn và gõ trên đó.' },
      { title: 'Hoặc dùng cáp USB-C', text: 'Để kết nối ổn định hơn, nối thiết bị bằng cáp USB-C và bật chia sẻ mạng qua USB trên thiết bị: khi đó Vitral dùng cáp, không cần Wi-Fi.' },
    ],
    faq: [
      { q: 'Kết nối không dây có an toàn không?', a: 'Có. Vitral mã hóa đầu cuối kết nối bằng ML-KEM-768 và X25519, thiết bị được ghép đôi trước khi kết nối, và không có chế độ không mã hóa.' },
      { q: 'Vì sao dùng cáp USB-C thay vì Wi-Fi?', a: 'Cáp USB-C nhanh và ổn định hơn Wi-Fi: không thiết bị nào khác dùng chung và không mất dữ liệu. Vitral tự nhận ra cáp và không cần trình điều khiển cho nó.' },
      { q: 'Có thể phản chiếu màn hình thay vì mở rộng không?', a: 'Có. Với Vitral, mỗi thiết bị có thể nhận một màn hình riêng để mở rộng desktop, hoặc bản sao của một màn hình PC đã có.' },
    ],
  },
};

export default vi;
