<!-- SPDX-License-Identifier: CC-BY-4.0 -->
<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../assets/readme/banner-zh-TW-dark.svg">
    <img src="../assets/readme/banner-zh-TW-light.svg" alt="Vitral — 任何手機、平板或瀏覽器，都能成為電腦的另一個螢幕" width="100%">
  </picture>
</h1>

<p align="center"><sub>
  <a href="../../README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.pt.md">Português (Brasil)</a> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <a href="README.it.md">Italiano</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.ru.md">Русский</a><br>
  <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh.md">简体中文</a> · <b>繁體中文</b> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.hi.md">हिन्दी</a>
</sub></p>

<p align="center">
  自由且開放原始碼，裝置上不必安裝任何東西。<br>
  <sub>本文是<a href="../../README.md">英文 README</a>的譯文；如有出入，以英文版為準。</sub>
</p>

<p align="center">
  <a href="../../LICENSING.md"><img src="../assets/readme/badge-license.svg" alt="授權：AGPL-3.0" height="28"></a>
  <a href="#下載"><img src="../assets/readme/badge-platforms.svg" alt="電腦：Windows 與 Linux" height="28"></a>
  <a href="#運作方式"><img src="../assets/readme/badge-receiver.svg" alt="螢幕：任何瀏覽器" height="28"></a>
  <a href="https://vitral.sh/zh-tw/"><img src="../assets/readme/badge-languages.svg" alt="18 種語言" height="28"></a>
</p>

<p align="center">
  <a href="https://vitral.sh/zh-tw/">官方網站</a> ·
  <a href="#下載">下載</a> ·
  <a href="../overview.md">文件</a> ·
  <a href="#支持-vitral">支持</a>
</p>

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-zh-TW.svg" alt="請我們喝杯咖啡" height="36"></a>
</p>

<p align="center">
  <img src="../assets/readme/window-moves.gif" alt="Linux 桌面與手機並排：一個終端機視窗被拖出顯示器，落到手機上，文字依然清晰" width="880">
  <br><sub>實際錄影：一個視窗從 Linux 桌面移到開啟了網頁的手機上。</sub>
</p>

## 簡介

Vitral 是一款自由且開放原始碼的軟體，能把手機、平板、iPad、舊筆電或任何瀏覽器變成 Windows 或 Linux 電腦的第二台顯示器，透過 Wi-Fi 或 USB-C 線連接。裝置上不必安裝任何東西：掃描 QR 碼，開啟一個網頁即可。每台裝置都可以延伸桌面或鏡像桌面，還能同時連接多台，支援觸控、鍵盤和聲音。文字逐像素傳送，只有移動的部分以影片傳送，連線全程端對端加密，免帳號，不經雲端。

## 下載

| 電腦 | 套件 |
|---|---|
| **Windows** 10 與 11，x86-64 | `.zip`：解壓縮後開啟 `vitral.exe` |
| **Linux**（GNOME、KDE Plasma、Sway 或 Hyprland），x86-64 | `.tar.gz`：解壓縮後執行 `vitral` |
| **Raspberry Pi** 4 與 5 | [指南（英文）](../raspberry-pi.md) |

可在 **[vitral.sh](https://vitral.sh/zh-tw/#download)** 或[版本發布頁面](https://github.com/mirrolabs/vitral/releases)下載。Mac 可以在瀏覽器中當作螢幕使用。

## 三個步驟

1. 在電腦上**開啟 Vitral**。
2. 用手機或平板**掃描**畫面上的 **QR 碼**，網頁會在瀏覽器中開啟。
3. **完成。** 多了一個螢幕：把視窗拖過去，直接在上面點按和輸入。

## 功能

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/features-zh-TW-still.svg">
    <img src="../assets/readme/features-zh-TW.svg" alt="Vitral 的 12 項功能，逐一展示: 同時使用多個螢幕; 像素級精確的文字; 只有移動的地方才用影片; 延伸或鏡像; 觸控與鍵盤; 聲音; Wi-Fi 或 USB-C; 後量子加密; 免帳號，不經雲端; 18 種語言; Windows 與 Linux; 任何瀏覽器" width="640">
  </picture>
</p>

<details>
<summary>全部 12 項功能</summary>

- **同時使用多個螢幕**：手機、平板和筆電，每台都是獨立的顯示器。
- **像素級精確的文字**：無損，逐像素還原。
- **只有移動的地方才用影片**：由 GPU 編碼，其餘保持精確。
- **延伸或鏡像**：獨立螢幕，或複製現有螢幕。
- **觸控與鍵盤**：在裝置上點按、捲動和輸入。
- **聲音**：電腦的聲音在裝置上播放。
- **Wi-Fi 或 USB-C**：或用傳輸線，連線更穩定。
- **後量子加密**：Noise 結合 ML-KEM-768 + X25519。先配對，一律加密。
- **免帳號，不經雲端**：從電腦直達裝置。
- **18 種語言**：應用程式和網頁都說你的語言。
- **Windows 與 Linux**：Windows 10 與 11，以及主流 Linux 桌面。
- **任何瀏覽器**：Android、iOS、筆電和電視。

</details>

## 運作方式

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/how-zh-TW-still.svg">
    <img src="../assets/readme/how-zh-TW.svg" alt="螢幕擷取 (電腦上的) → 哪裡變了？ 沒有變化: 不傳送任何資料; 文字、靜止區域: 精確圖塊 (無損); 移動區域: 影片圖塊 (系統編解碼器) → 加密連線 (WebTransport · WebSocket) → Wi-Fi 或 USB-C → 瀏覽器接收端 (WebAssembly) → Canvas (裝置上的)" width="440">
  </picture>
</p>

電腦擷取螢幕畫面，並切成 32×32 像素的圖塊。持續變化的圖塊透過系統內建的編解碼器以影片傳送；其餘內容精確傳送並保存在裝置上，所以視窗移動時是在裝置上直接複製，而不必重新傳送。連線全程端對端加密，接收端是編譯成 WebAssembly 的 Rust 程式，在 canvas 上繪製畫面。

連線使用 Noise 協定，並採用混合式後量子金鑰交換（ML-KEM-768 + X25519），金鑰同時取決於兩者。這能保護金鑰交換免受「先儲存、後解密」攻擊：今天錄下的流量，日後即使有量子電腦只攻破了 X25519，也無法被解密。詳見 [SECURITY.md](../../SECURITY.md#how-vitral-protects-you)。

協定是開放的，規格見 [`spec/`](../../spec/protocol-v0.md)：任何人都可以撰寫自己的傳送端或接收端。

<p align="center">
  <img src="../assets/readme/tiles.svg" alt="一個視窗在 32×32 像素的圖塊網格上移動：它經過的圖塊以影片方式亮起，停下後又恢復為精確圖塊" width="880">
</p>

Vitral 也是一個可嵌入的引擎：[`vitral-engine`](../../crates/vitral-engine)、[`vitral-proto`](../../crates/vitral-proto) 與 [`vitral-web`](../../crates/vitral-web)，開放協定的文件在 [`spec/`](../../spec) 中。

更多（英文）：[概覽](../overview.md) ·
[架構](../architecture.md) ·
[影片](../video.md) ·
[音訊](../audio.md) ·
[USB](../usb.md) ·
[安全性](../security.md) ·
[協定](../../spec/protocol-v0.md)

<details>
<summary><b>從原始碼建置</b></summary>

<br>

需要較新的 Rust 穩定版工具鏈。在 Linux 上還需要 `libxkbcommon-dev`、`libpipewire-0.3-dev`、`clang`、`libgstreamer1.0-dev`、`libgstreamer-plugins-base1.0-dev`、`libasound2-dev`、`libgbm-dev`、`libwayland-dev` 和 `libxcb1-dev`。

```sh
git clone https://github.com/mirrolabs/vitral
cd vitral
scripts/build-web.sh                # the browser receiver: wasm32 target and wasm-bindgen-cli
cargo run --release --bin vitral    # the application
cargo test --workspace              # the tests
```

在終端機中個別執行各個部分：[docs/overview.md](../overview.md#running-from-source)。測試、模糊測試和跨機器測試：[docs/testing.md](../testing.md)。

</details>

<details>
<summary><b>常見問題</b></summary>

<br>

**手機或平板上需要安裝什麼嗎？** 不需要。只有電腦執行 Vitral；裝置掃描 QR 碼後會開啟一個網頁。

**哪些電腦可以分享螢幕？** Windows 10 與 11，以及使用 GNOME、KDE Plasma、Sway、Hyprland 或 Raspberry Pi OS 的 Linux。Mac 可以在瀏覽器中當作螢幕使用。

**我的畫面會經過伺服器嗎？** 不會。畫面加密後直接透過你的區域網路或 USB 線傳送。

**需要 HDMI 假負載（dummy plug）嗎？** 不需要。在 Windows 上由 Vitral 自己的顯示驅動程式新增螢幕；在 Linux 上由桌面新增（Wayland 工作階段中的 GNOME、KDE Plasma 6、Sway 或 Hyprland）。

**小平板放在高解析度螢幕旁邊呢？** 每台裝置的螢幕有自己的縮放比例：預設平板 175 %、手機 150 %，在桌面允許的情況下，可在應用程式中設為 100 至 250 %。

**免費嗎？** 是的。Vitral 以 AGPL-3.0 開放原始碼，封閉產品可以取得商業授權。

</details>

## 給開發者與 AI 代理

Vitral 是以 Rust 撰寫、面向瀏覽器的低延遲遠端顯示：畫面透過 WebTransport 或 WebSocket 傳到 WebAssembly 接收端，或傳到你自己的程式。文字逐像素精確，人與視覺模型都能讀；只傳送變動的區域，只有移動的地方才用影片。輸入（指標、鍵盤、觸控）回傳並注入桌面，協定是開放的（[`spec/`](../../spec)）。它適用於觀看並操作桌面的 computer-use 代理、沙箱、雲端桌面、資訊站和 OEM 裝置。crate、headless 範例與沙箱建置方式見 [docs/embedding.md](../embedding.md)（英文）。

## 支持 Vitral

Vitral 免費，沒有廣告、帳號或追蹤。如果它對你有幫助，可以請我們喝杯咖啡。

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-zh-TW.svg" alt="請我們喝杯咖啡" height="52"></a>
</p>

## 參與貢獻

歡迎貢獻。請先閱讀 [CONTRIBUTING.md](../../CONTRIBUTING.md)（英文），其中說明了工作流程、程式碼規範和來源規則。貢獻需要接受[貢獻者授權協議](../../CLA.md)（英文），只需在第一個 pull request 中留下一則留言，一次即可。安全問題請依 [SECURITY.md](../../SECURITY.md) 回報，不要提交公開 issue。

## 授權

程式碼是以 [AGPL-3.0-only](../../LICENSES/AGPL-3.0-only.txt) 發布的自由軟體；規格與文件採用 [CC-BY-4.0](../../LICENSES/CC-BY-4.0.txt)。「Vitral」及其標誌是 Mirrolabs 的商標（[TRADEMARKS.md](../../TRADEMARKS.md)）。

## 商業授權

Vitral 以 AGPL-3.0 免費提供。企業若希望在專有產品、SaaS 或雲端服務、AI 代理與 computer use 平台或 OEM 裝置中使用它的引擎、協定實作或瀏覽器接收端，而不承擔 AGPL 的義務，可以取得商業授權。詳見 [LICENSING.md](../../LICENSING.md#commercial-licensing)（英文）；聯絡方式：[hola@mirrolabs.com](mailto:hola@mirrolabs.com)。
