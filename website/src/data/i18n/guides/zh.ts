// SPDX-License-Identifier: CC-BY-4.0
import type { GuidesCopy } from '../../guides';

const zh: GuidesCopy = {
  kicker: '教程',
  title: '分步教程。',
  steps: '步骤',
  faq: '常见问题',
  more: '更多教程',
  download: '下载 Vitral',
  home: 'Vitral',
  windows: {
    nav: 'Windows 副屏',
    title: '平板当 Windows 10/11 电脑副屏 — Vitral',
    description: '如何把平板、手机或 iPad 当作 Windows 10 和 11 的副屏：安装 Vitral，扫描二维码，通过 Wi-Fi 或 USB-C 扩展桌面。',
    h1: '在 Windows 上把平板或手机当副屏',
    lead: 'Vitral 可以通过 Wi-Fi 或 USB-C 线，把平板、手机、iPad 或笔记本添加为 Windows 10 或 11 电脑的又一台显示器。设备只需要浏览器，无需安装任何东西。',
    steps: [
      { title: '在电脑上安装 Vitral', text: '在 PowerShell 中运行一条命令安装，或下载 .zip，解压后打开 vitral.exe。安装不需要管理员权限。扩展屏幕和放行防火墙需要一次管理员权限。' },
      { title: 'Windows 提示时允许运行', text: '这个测试版还没有签名。如果 Windows 显示“Windows 已保护你的电脑”，点击“更多信息”，再点击“仍要运行”。' },
      { title: '连接设备', text: '让平板或手机和电脑连接同一个 Wi-Fi，或用 USB-C 线连接。' },
      { title: '扫描二维码', text: '在 Vitral 中选择扩展或镜像桌面，然后用设备扫描二维码，屏幕会在它的浏览器中打开。' },
      { title: '当作显示器使用', text: 'Windows 会多出一台显示器：把窗口拖过去，在设备上点按和打字。用同样的方法可以添加更多设备。' },
    ],
    faq: [
      { q: 'Windows 10 能用吗？', a: '能。Vitral 支持 x86-64 电脑上的 Windows 10 和 Windows 11，平板或手机在两者上都能当副屏。' },
      { q: 'Windows 上能加几台显示器？', a: '使用 Vitral，一台 Windows 电脑可以同时有多台设备作为显示器，每台都是独立的屏幕。能流畅运行几台，取决于电脑和 Wi-Fi。' },
      { q: '为什么打开 Vitral 时 Windows 会警告？', a: 'Vitral 的这个测试版还没有签名，所以 Windows 无法识别发布者。代码是开源的，每个下载都可以用公布的 SHA-256 校验。' },
    ],
  },
  linux: {
    nav: 'Linux 副屏',
    title: 'Linux 副屏：GNOME、KDE Plasma、Sway、Hyprland 扩展屏幕 — Vitral',
    description: '如何在 GNOME、KDE Plasma、Sway 或 Hyprland 的 Linux 上，通过 Wi-Fi 或 USB-C 把平板、手机或笔记本当作第二屏幕。免费开源，无需 root。',
    h1: '在 Linux 上把平板或手机当副屏',
    lead: 'Vitral 可以把平板、手机或笔记本添加为 GNOME、KDE Plasma、Sway、Hyprland 或 Raspberry Pi OS 的 Linux 桌面的又一台显示器。它运行在用户空间：不需要内核模块，也不需要 root。',
    steps: [
      { title: '安装 Vitral', text: '在终端中运行一条命令安装，或下载 .tar.gz，解压后运行 vitral。只为当前用户安装。' },
      { title: '确认桌面环境', text: '支持 x86-64 电脑上的 GNOME、KDE Plasma、Sway 和 Hyprland，以及树莓派 4 或 5 上的 Raspberry Pi OS。' },
      { title: '连接设备', text: '让平板或手机和电脑连接同一个 Wi-Fi，或用 USB-C 线连接。' },
      { title: '扫描二维码', text: '打开 Vitral，选择扩展或镜像桌面，用设备扫描二维码，屏幕会在它的浏览器中打开。' },
      { title: '把窗口移过去', text: '设备就是桌面的又一台显示器：像对待任何显示器一样把窗口移过去，并在上面点按和打字。' },
    ],
    faq: [
      { q: 'Vitral 支持 Wayland 吗？', a: '支持。Vitral 可以在 Wayland 下的 GNOME、KDE Plasma、Sway 和 Hyprland 上运行：在 GNOME 上通过 PipeWire 录制屏幕，在 Sway 和 Hyprland 上通过 screencopy。' },
      { q: '需要 root 或内核模块吗？', a: '不需要。Vitral 只在用户空间运行，没有内核模块，也不需要 root，安装程序会把它放在你自己用户的目录中。' },
      { q: '树莓派能当电脑或屏幕吗？', a: '两者都可以。装有 Raspberry Pi OS 的树莓派 4 或 5 可以用 Vitral 共享自己的桌面，装有 Chromium 的树莓派也可以作为另一台电脑的屏幕。' },
    ],
  },
  wireless: {
    nav: '无线扩展屏幕',
    title: '无线扩展屏幕：Wi-Fi 或 USB-C 副屏 — Vitral',
    description: '通过 Wi-Fi 无线把电脑屏幕扩展或镜像到平板、手机，也可用 USB-C 获得更稳定的连接。加密、免费、无需安装。',
    h1: '通过 Wi-Fi 无线扩展屏幕',
    lead: 'Vitral 通过局域网 Wi-Fi，把 Windows 或 Linux 电脑的屏幕扩展或镜像到平板、手机或笔记本上，不需要线缆，设备上也无需安装。想要更稳定的连接，可以选用 USB-C 线。',
    steps: [
      { title: '在电脑上安装 Vitral', text: '支持 Windows 10 或 11，以及使用 GNOME、KDE Plasma、Sway 或 Hyprland 的 Linux，可用一条命令安装或下载安装包。' },
      { title: '连接同一个 Wi-Fi', text: '让电脑和设备连接同一个局域网。画面直接在两者之间加密传输，不经过任何服务器。' },
      { title: '扫描二维码', text: '用设备扫描 Vitral 显示的二维码，浏览器会打开屏幕，可扩展也可镜像。' },
      { title: '听声音、触控操作', text: '电脑的声音在设备上播放，你可以在上面点按、滚动和打字。' },
      { title: '或使用 USB-C 线', text: '想要更稳定的连接，用 USB-C 线连接设备，并在设备上打开 USB 网络共享：Vitral 就会改用线缆，不需要 Wi-Fi。' },
    ],
    faq: [
      { q: '无线连接安全吗？', a: '安全。Vitral 使用 ML-KEM-768 和 X25519 对连接进行端到端加密，设备连接前先配对，而且没有不加密的模式。' },
      { q: '为什么用 USB-C 线而不是 Wi-Fi？', a: 'USB-C 线比 Wi-Fi 更快、更稳定：没有其他设备共用，数据也不会丢失。Vitral 会自动识别线缆，不需要额外驱动。' },
      { q: '可以镜像屏幕而不是扩展吗？', a: '可以。使用 Vitral，每台设备既可以获得一块扩展桌面的独立屏幕，也可以获得电脑已有屏幕的副本。' },
    ],
  },
};

export default zh;
