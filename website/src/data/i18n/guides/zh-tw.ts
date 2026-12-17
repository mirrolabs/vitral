// SPDX-License-Identifier: CC-BY-4.0
import type { GuidesCopy } from '../../guides';

const zhTw: GuidesCopy = {
  kicker: '教學',
  title: '逐步教學。',
  steps: '步驟',
  faq: '常見問題',
  more: '更多教學',
  download: '下載 Vitral',
  home: 'Vitral',
  windows: {
    nav: 'Windows 第二螢幕',
    title: '平板當 Windows 10/11 第二螢幕 — Vitral',
    description: '如何把平板、手機或 iPad 當作 Windows 10 和 11 的第二螢幕：安裝 Vitral，掃描 QR 碼，透過 Wi-Fi 或 USB-C 延伸桌面。',
    h1: '在 Windows 上把平板或手機當第二螢幕',
    lead: 'Vitral 可以透過 Wi-Fi 或 USB-C 線，把平板、手機、iPad 或筆電加入為 Windows 10 或 11 電腦的另一台顯示器。裝置只需要瀏覽器，不必安裝任何東西。',
    steps: [
      { title: '在電腦上安裝 Vitral', text: '在 PowerShell 中執行一行指令安裝，或下載 .zip，解壓縮後開啟 vitral.exe。安裝不需要系統管理員權限。延伸螢幕與開放防火牆需要一次系統管理員權限。' },
      { title: 'Windows 警告時允許執行', text: '這個測試版尚未簽署。如果 Windows 顯示「Windows 已保護您的電腦」，請按「其他資訊」，再按「仍要執行」。' },
      { title: '連接裝置', text: '讓平板或手機和電腦連上同一個 Wi-Fi，或用 USB-C 線連接。' },
      { title: '掃描 QR 碼', text: '在 Vitral 中選擇延伸或鏡像桌面，再用裝置掃描 QR 碼，螢幕會在它的瀏覽器中開啟。' },
      { title: '當作顯示器使用', text: 'Windows 會多一台顯示器：把視窗拖過去，在裝置上點按和打字。用同樣方式可加入更多裝置。' },
    ],
    faq: [
      { q: 'Windows 10 可以用嗎？', a: '可以。Vitral 支援 x86-64 電腦上的 Windows 10 和 Windows 11，平板或手機在兩者上都能當第二螢幕。' },
      { q: 'Windows 上能加幾台顯示器？', a: '使用 Vitral，一台 Windows 電腦可同時有多台裝置作為顯示器，每台都是獨立的螢幕。能流暢執行幾台，取決於電腦和 Wi-Fi。' },
      { q: '為什麼開啟 Vitral 時 Windows 會警告？', a: 'Vitral 的這個測試版尚未簽署，所以 Windows 無法辨識發行者。程式碼是開源的，每個下載都能用公布的 SHA-256 驗證。' },
    ],
  },
  linux: {
    nav: 'Linux 第二螢幕',
    title: 'Linux 第二螢幕：GNOME、KDE Plasma、Sway、Hyprland — Vitral',
    description: '如何在 GNOME、KDE Plasma、Sway 或 Hyprland 的 Linux 上，透過 Wi-Fi 或 USB-C 把平板、手機或筆電當作第二螢幕。免費開源，不需要 root。',
    h1: '在 Linux 上把平板或手機當第二螢幕',
    lead: 'Vitral 可以把平板、手機或筆電加入為 GNOME、KDE Plasma、Sway、Hyprland 或 Raspberry Pi OS 的 Linux 桌面的另一台顯示器。它在使用者空間執行：不需要核心模組，也不需要 root。',
    steps: [
      { title: '安裝 Vitral', text: '在終端機執行一行指令安裝，或下載 .tar.gz，解壓縮後執行 vitral。只為目前的使用者安裝。' },
      { title: '確認桌面環境', text: '支援 x86-64 電腦上的 GNOME、KDE Plasma、Sway 和 Hyprland，以及樹莓派 4 或 5 上的 Raspberry Pi OS。' },
      { title: '連接裝置', text: '讓平板或手機和電腦連上同一個 Wi-Fi，或用 USB-C 線連接。' },
      { title: '掃描 QR 碼', text: '開啟 Vitral，選擇延伸或鏡像桌面，用裝置掃描 QR 碼，螢幕會在它的瀏覽器中開啟。' },
      { title: '把視窗移過去', text: '裝置就是桌面的另一台顯示器：像對待任何顯示器一樣把視窗移過去，並在上面點按和打字。' },
    ],
    faq: [
      { q: 'Vitral 支援 Wayland 嗎？', a: '支援。Vitral 可在 Wayland 下的 GNOME、KDE Plasma、Sway 和 Hyprland 上執行：在 GNOME 上透過 PipeWire 錄製螢幕，在 Sway 和 Hyprland 上透過 screencopy。' },
      { q: '需要 root 或核心模組嗎？', a: '不需要。Vitral 只在使用者空間執行，沒有核心模組，也不需要 root，安裝程式會把它放在你自己使用者的資料夾中。' },
      { q: '樹莓派可以當電腦或螢幕嗎？', a: '兩者都可以。裝有 Raspberry Pi OS 的樹莓派 4 或 5 可以用 Vitral 分享自己的桌面，裝有 Chromium 的樹莓派也能當另一台電腦的螢幕。' },
    ],
  },
  wireless: {
    nav: '無線延伸螢幕',
    title: '無線延伸螢幕：Wi-Fi 或 USB-C 第二螢幕 — Vitral',
    description: '透過 Wi-Fi 無線把電腦螢幕延伸或鏡像到平板、手機，也可用 USB-C 取得更穩定的連線。加密、免費、免安裝。',
    h1: '透過 Wi-Fi 無線延伸螢幕',
    lead: 'Vitral 透過區域網路的 Wi-Fi，把 Windows 或 Linux 電腦的螢幕延伸或鏡像到平板、手機或筆電上，不需要線材，裝置上也不必安裝。想要更穩定的連線，可以選用 USB-C 線。',
    steps: [
      { title: '在電腦上安裝 Vitral', text: '支援 Windows 10 或 11，以及使用 GNOME、KDE Plasma、Sway 或 Hyprland 的 Linux，可用一行指令安裝或下載安裝檔。' },
      { title: '連上同一個 Wi-Fi', text: '讓電腦和裝置連上同一個區域網路。畫面直接在兩者之間加密傳輸，不經過任何伺服器。' },
      { title: '掃描 QR 碼', text: '用裝置掃描 Vitral 顯示的 QR 碼，瀏覽器會開啟螢幕，可延伸也可鏡像。' },
      { title: '聽聲音、觸控操作', text: '電腦的聲音在裝置上播放，你可以在上面點按、捲動和打字。' },
      { title: '或使用 USB-C 線', text: '想要更穩定的連線，用 USB-C 線連接裝置，並在裝置上開啟 USB 網路共用：Vitral 就會改用線材，不需要 Wi-Fi。' },
    ],
    faq: [
      { q: '無線連線安全嗎？', a: '安全。Vitral 使用 ML-KEM-768 和 X25519 對連線進行端對端加密，裝置連線前會先配對，而且沒有不加密的模式。' },
      { q: '為什麼用 USB-C 線而不是 Wi-Fi？', a: 'USB-C 線比 Wi-Fi 更快、更穩定：沒有其他裝置共用，資料也不會遺失。Vitral 會自動辨識線材，不需要額外驅動程式。' },
      { q: '可以鏡像螢幕而不是延伸嗎？', a: '可以。使用 Vitral，每台裝置可以取得一個延伸桌面的獨立螢幕，或電腦現有螢幕的副本。' },
    ],
  },
};

export default zhTw;
