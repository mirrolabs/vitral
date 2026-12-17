<!-- SPDX-License-Identifier: CC-BY-4.0 -->
<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../assets/readme/banner-zh-dark.svg">
    <img src="../assets/readme/banner-zh-light.svg" alt="Vitral — 任何手机、平板或浏览器，都能成为电脑的又一块屏幕" width="100%">
  </picture>
</h1>

<p align="center"><sub>
  <a href="../../README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.pt.md">Português (Brasil)</a> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <a href="README.it.md">Italiano</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.ru.md">Русский</a><br>
  <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <b>简体中文</b> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.hi.md">हिन्दी</a>
</sub></p>

<p align="center">
  自由开源，设备端无需安装任何东西。<br>
  <sub>本文是<a href="../../README.md">英文 README</a>的译文；如有出入，以英文版为准。</sub>
</p>

<p align="center">
  <a href="../../LICENSING.md"><img src="../assets/readme/badge-license.svg" alt="许可证：AGPL-3.0" height="28"></a>
  <a href="#下载"><img src="../assets/readme/badge-platforms.svg" alt="电脑：Windows 和 Linux" height="28"></a>
  <a href="#工作原理"><img src="../assets/readme/badge-receiver.svg" alt="屏幕：任意浏览器" height="28"></a>
  <a href="https://vitral.sh/zh/"><img src="../assets/readme/badge-languages.svg" alt="18 种语言" height="28"></a>
</p>

<p align="center">
  <a href="https://vitral.sh/zh/">官网</a> ·
  <a href="#下载">下载</a> ·
  <a href="../overview.md">文档</a> ·
  <a href="#支持-vitral">支持</a>
</p>

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-zh.svg" alt="请我们喝杯咖啡" height="36"></a>
</p>

<p align="center">
  <img src="../assets/readme/window-moves.gif" alt="Linux 桌面和手机并排：一个终端窗口被拖出显示器，落到手机上，文字依然清晰" width="880">
  <br><sub>真实录屏：一个窗口从 Linux 桌面移到打开了网页的手机上。</sub>
</p>

## 简介

Vitral 是一款自由开源软件，能把手机、平板、iPad、旧笔记本电脑或任意浏览器变成 Windows 或 Linux 电脑的第二台显示器，通过 Wi-Fi 或 USB-C 线连接。设备上无需安装任何东西：扫描二维码，打开一个网页即可。每台设备都可以扩展桌面或镜像桌面，还能同时连接多台，支持触控、键盘和声音。文字逐像素传输，只有运动的部分以视频传输，连接全程端到端加密，无需账号，不经云端。

## 下载

| 电脑 | 安装包 |
|---|---|
| **Windows** 10 和 11，x86-64 | `.zip`：解压后打开 `vitral.exe` |
| **Linux**（GNOME、KDE Plasma、Sway 或 Hyprland），x86-64 | `.tar.gz`：解压后运行 `vitral` |
| **树莓派** 4 和 5 | [指南（英文）](../raspberry-pi.md) |

可在 **[vitral.sh](https://vitral.sh/zh/#download)** 或 [发布页面](https://github.com/mirrolabs/vitral/releases)下载。Mac 可以在浏览器中作为屏幕使用。

## 三步上手

1. 在电脑上**打开 Vitral**。
2. 用手机或平板**扫描**它显示的**二维码**，网页会在浏览器中打开。
3. **完成。** 多了一块屏幕：把窗口拖过去，直接在上面点按和输入。

## 功能

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/features-zh-still.svg">
    <img src="../assets/readme/features-zh.svg" alt="Vitral 的 12 项功能，逐一展示: 多块屏幕同时使用; 文字像素级精确; 只有运动的地方才用视频; 扩展或复制; 触控和键盘; 声音; Wi-Fi 或 USB-C; 后量子加密; 无需账号，不经云端; 18 种语言; Windows 和 Linux; 任意浏览器" width="640">
  </picture>
</p>

<details>
<summary>全部 12 项功能</summary>

- **多块屏幕同时使用**：手机、平板和笔记本，每台都是独立的显示器。
- **文字像素级精确**：无损，逐像素还原。
- **只有运动的地方才用视频**：由 GPU 编码，其余保持精确。
- **扩展或复制**：独立屏幕，或复制现有屏幕。
- **触控和键盘**：在设备上点按、滚动和输入。
- **声音**：电脑的声音在设备上播放。
- **Wi-Fi 或 USB-C**：或用数据线，连接更稳定。
- **后量子加密**：Noise 结合 ML-KEM-768 + X25519。先配对，始终加密。
- **无需账号，不经云端**：从电脑直达设备。
- **18 种语言**：应用和网页都会说你的语言。
- **Windows 和 Linux**：Windows 10 和 11，以及主流 Linux 桌面。
- **任意浏览器**：Android、iOS、笔记本和电视。

</details>

## 工作原理

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/how-zh-still.svg">
    <img src="../assets/readme/how-zh.svg" alt="屏幕采集 (电脑上的) → 哪里变了？ 没有变化: 不发送任何数据; 文字、静止区域: 精确图块 (无损); 运动区域: 视频图块 (系统编解码器) → 加密连接 (WebTransport · WebSocket) → Wi-Fi 或 USB-C → 浏览器接收端 (WebAssembly) → Canvas (设备上的)" width="440">
  </picture>
</p>

电脑采集屏幕画面，并把它切成 32×32 像素的图块。持续变化的图块通过系统自带的编解码器以视频传输；其余内容精确发送并缓存在设备上，所以窗口移动时是在设备上直接复制，而不必重新发送。连接全程端到端加密，接收端是编译为 WebAssembly 的 Rust 程序，在 canvas 上绘制画面。

连接使用 Noise 协议，并采用混合后量子密钥交换（ML-KEM-768 + X25519），密钥同时取决于两者。这能保护密钥交换免受“先存储、后解密”攻击：今天录下的流量，日后即使有量子计算机只攻破了 X25519，也无法被解密。详见 [SECURITY.md](../../SECURITY.md#how-vitral-protects-you)。

协议是开放的，规范见 [`spec/`](../../spec/protocol-v0.md)：任何人都可以编写自己的发送端或接收端。

<p align="center">
  <img src="../assets/readme/tiles.svg" alt="一个窗口在 32×32 像素的图块网格上移动：它经过的图块以视频方式点亮，停下后又恢复为精确图块" width="880">
</p>

Vitral 也是一个可嵌入的引擎：[`vitral-engine`](../../crates/vitral-engine)、[`vitral-proto`](../../crates/vitral-proto) 和 [`vitral-web`](../../crates/vitral-web)，开放协议的文档在 [`spec/`](../../spec) 中。

更多（英文）: [概览](../overview.md) ·
[架构](../architecture.md) ·
[视频](../video.md) ·
[音频](../audio.md) ·
[USB](../usb.md) ·
[安全](../security.md) ·
[协议](../../spec/protocol-v0.md)

<details>
<summary><b>从源码构建</b></summary>

<br>

需要较新的 Rust 稳定版工具链。在 Linux 上还需要 `libxkbcommon-dev`、 `libpipewire-0.3-dev`、`clang`、`libgstreamer1.0-dev`、 `libgstreamer-plugins-base1.0-dev`、`libasound2-dev`、`libgbm-dev`、`libwayland-dev` 和 `libxcb1-dev`。

```sh
git clone https://github.com/mirrolabs/vitral
cd vitral
scripts/build-web.sh                # the browser receiver: wasm32 target and wasm-bindgen-cli
cargo run --release --bin vitral    # the application
cargo test --workspace              # the tests
```

在终端里单独运行各个部分：[docs/overview.md](../overview.md#running-from-source)。测试、模糊测试和跨机器测试：[docs/testing.md](../testing.md)。

</details>

<details>
<summary><b>常见问题</b></summary>

<br>

**手机或平板上需要安装什么吗？** 不需要。只有电脑运行 Vitral；设备扫描二维码后会打开一个网页。

**哪些电脑可以共享屏幕？** Windows 10 和 11，以及使用 GNOME、KDE Plasma、Sway、Hyprland 或 Raspberry Pi OS 的 Linux。Mac 可以在浏览器中作为屏幕使用。

**我的屏幕会经过服务器吗？** 不会。画面加密后直接通过你的局域网或 USB 线传输。

**需要 HDMI 假负载（dummy plug）吗？** 不需要。在 Windows 上由 Vitral 自己的显示驱动程序添加屏幕；在 Linux 上由桌面添加（Wayland 会话中的 GNOME、KDE Plasma 6、Sway 或 Hyprland）。

**小平板放在高分辨率显示器旁边呢？** 每台设备的屏幕都有自己的缩放比例：默认平板 175 %、手机 150 %，在桌面允许的情况下，可在应用中设为 100 至 250 %。

**免费吗？** 免费。Vitral 以 AGPL-3.0 开源，闭源产品可以获取商业许可。

</details>

## 面向开发者和 AI 智能体

Vitral 是一个用 Rust 编写、面向浏览器的低延迟远程显示：画面通过 WebTransport 或 WebSocket 传到 WebAssembly 接收端，或传到你自己的程序。文字逐像素精确，人和视觉模型都能读；只发送变化的区域，只有运动的地方才用视频。输入（指针、键盘、触控）回传并注入桌面，协议是开放的（[`spec/`](../../spec)）。它适用于观察并操作桌面的 computer-use 智能体、沙箱、云桌面、自助终端和 OEM 设备。crate、headless 示例和沙箱搭建方法见 [docs/embedding.md](../embedding.md)（英文）。

## 支持 Vitral

Vitral 免费，没有广告、账号或追踪。如果它对你有帮助，可以请我们喝杯咖啡。

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-zh.svg" alt="请我们喝杯咖啡" height="52"></a>
</p>

## 参与贡献

欢迎贡献。请先阅读 [CONTRIBUTING.md](../../CONTRIBUTING.md)（英文），其中说明了工作流程、代码规范和来源规则。贡献需要接受[贡献者许可协议](../../CLA.md)（英文），只需在第一个 pull request 中发表一条评论，一次即可。安全问题请按 [SECURITY.md](../../SECURITY.md) 报告，不要提交公开 issue。

## 许可证

代码是以 [AGPL-3.0-only](../../LICENSES/AGPL-3.0-only.txt) 发布的自由软件；规范和文档采用 [CC-BY-4.0](../../LICENSES/CC-BY-4.0.txt)。“Vitral”及其标志是 Mirrolabs 的商标（[TRADEMARKS.md](../../TRADEMARKS.md)）。

## 商业许可

Vitral 以 AGPL-3.0 免费提供。企业如果希望在专有产品、SaaS 或云服务、AI 智能体与 computer use 平台或 OEM 设备中使用它的引擎、协议实现或浏览器接收端，而不承担 AGPL 的义务，可以获取商业许可。详见 [LICENSING.md](../../LICENSING.md#commercial-licensing)（英文）；联系方式：[hola@mirrolabs.com](mailto:hola@mirrolabs.com)。
