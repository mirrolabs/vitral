<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/banner-dark.svg">
    <img src="docs/assets/readme/banner-light.svg" alt="Vitral — Any phone, tablet or browser becomes another screen for your PC" width="100%">
  </picture>
</h1>

<p align="center"><sub>
  <b>English</b> · <a href="docs/readme/README.es.md">Español</a> · <a href="docs/readme/README.pt.md">Português (Brasil)</a> · <a href="docs/readme/README.fr.md">Français</a> · <a href="docs/readme/README.de.md">Deutsch</a> · <a href="docs/readme/README.it.md">Italiano</a> · <a href="docs/readme/README.nl.md">Nederlands</a> · <a href="docs/readme/README.pl.md">Polski</a> · <a href="docs/readme/README.ru.md">Русский</a><br>
  <a href="docs/readme/README.uk.md">Українська</a> · <a href="docs/readme/README.tr.md">Türkçe</a> · <a href="docs/readme/README.zh.md">简体中文</a> · <a href="docs/readme/README.zh-TW.md">繁體中文</a> · <a href="docs/readme/README.ja.md">日本語</a> · <a href="docs/readme/README.ko.md">한국어</a> · <a href="docs/readme/README.id.md">Bahasa Indonesia</a> · <a href="docs/readme/README.vi.md">Tiếng Việt</a> · <a href="docs/readme/README.hi.md">हिन्दी</a>
</sub></p>

<p align="center">
  Free and open source. Nothing to install on the device.
</p>

<p align="center">
  <a href="LICENSING.md"><img src="docs/assets/readme/badge-license.svg" alt="License: AGPL-3.0" height="28"></a>
  <a href="#download"><img src="docs/assets/readme/badge-platforms.svg" alt="PC: Windows and Linux" height="28"></a>
  <a href="#how-it-works"><img src="docs/assets/readme/badge-receiver.svg" alt="Screen: any browser" height="28"></a>
  <a href="https://vitral.sh"><img src="docs/assets/readme/badge-languages.svg" alt="18 languages" height="28"></a>
</p>

<p align="center">
  <a href="https://vitral.sh/en/">Website</a> ·
  <a href="#download">Download</a> ·
  <a href="docs/overview.md">Documentation</a> ·
  <a href="#support-vitral">Support</a>
</p>

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="docs/assets/readme/coffee.svg" alt="Buy us a coffee" height="36"></a>
</p>

<p align="center">
  <img src="docs/assets/readme/window-moves.gif" alt="A Linux desktop and a phone side by side: a terminal window is dragged off the monitor and lands on the phone, its text sharp" width="880">
  <br><sub>A real recording: a window moves from a Linux desktop onto a phone that opened a page.</sub>
</p>

## What it is

Vitral is free, open-source software that turns a phone, tablet, iPad, old laptop or any
browser into a second monitor for a Windows or Linux PC, over Wi-Fi or a USB-C cable. The
device installs nothing: it scans a QR code and opens a page. Each device can extend the
desktop or mirror it, several at once, with touch, keyboard and sound.
Text arrives pixel for pixel, only what moves travels as video, and the link is encrypted
end to end, with no accounts and no cloud.

## Download

| Computer | Package |
|---|---|
| **Windows** 10 and 11, x86-64 | `.zip`: unzip it and open `vitral.exe` |
| **Linux** with GNOME, KDE Plasma, Sway or Hyprland, x86-64 | `.tar.gz`: unpack it and run `vitral` |
| **Raspberry Pi** 4 and 5 | [Guide](docs/raspberry-pi.md) |

Get them at **[vitral.sh](https://vitral.sh/en/#download)** or on the
[releases page](https://github.com/mirrolabs/vitral/releases). A Mac works as a screen,
in its browser.

## Use it in three steps

1. **Open Vitral** on your PC.
2. **Scan the QR code** it shows with the phone or tablet. The page opens in its browser.
3. **Done.** It is one more screen: drag windows onto it, tap and type on it.

## Features

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/assets/readme/features-still.svg">
    <img src="docs/assets/readme/features.svg" alt="Vitral's 12 features, one after another: Several screens at once; Pixel-exact text; Video only where things move; Extend or clone; Touch and keyboard; Sound; Wi-Fi or USB-C; Post-quantum encryption; No accounts, no cloud; 18 languages; Windows and Linux; Any browser" width="640">
  </picture>
</p>

<details>
<summary>All 12 features</summary>

- **Several screens at once**: Phone, tablet and laptop, each its own monitor.
- **Pixel-exact text**: Lossless, pixel for pixel.
- **Video only where things move**: On the GPU; the rest is exact.
- **Extend or clone**: A screen of its own, or a copy.
- **Touch and keyboard**: Tap, scroll and type.
- **Sound**: Your PC's audio on the device.
- **Wi-Fi or USB-C**: Or a cable, for a steadier link.
- **Post-quantum encryption**: Noise, ML-KEM-768 + X25519. Paired first; never unencrypted.
- **No accounts, no cloud**: Straight from PC to device.
- **18 languages**: The app and page speak yours.
- **Windows and Linux**: Windows 10 and 11, and the main Linux desktops.
- **Any browser**: Android, iOS, laptops and TVs.

</details>

## How it works

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/assets/readme/how-still.svg">
    <img src="docs/assets/readme/how.svg" alt="How it works: the PC captures its screen and asks what changed. Nothing: nothing is sent. Text and still areas: exact tiles, lossless. Moving areas: video tiles, through the system's codec. Both go over an encrypted link (WebTransport or WebSocket), by Wi-Fi or USB-C, to a receiver in the browser (WebAssembly), which draws them on a canvas on the device." width="440">
  </picture>
</p>

The PC records its screen and cuts it into tiles of 32 by 32 pixels. Tiles that keep
changing travel as video through the system's own codecs; everything else is sent exact
and kept on the device, so a window that moves is copied there instead of sent again. The
link is encrypted end to end, and the receiver is Rust compiled to WebAssembly, drawing on a
canvas.

The link runs Noise with a hybrid post-quantum key exchange (ML-KEM-768 + X25519), whose
keys depend on both. This protects against harvest-now-decrypt-later attacks on the key
exchange: traffic recorded today cannot be decrypted later by a quantum computer that breaks
X25519 alone. See [SECURITY.md](SECURITY.md#how-vitral-protects-you).

The protocol is open and documented in [`spec/`](spec/protocol-v0.md): anyone can write
a sender or a receiver of their own.

<p align="center">
  <img src="docs/assets/readme/tiles.svg" alt="A window moves over a grid of 32 by 32 pixel tiles: the tiles it passes over light up as video, and once it rests they turn exact again" width="880">
</p>

Vitral is also an engine you can embed: [`vitral-engine`](crates/vitral-engine),
[`vitral-proto`](crates/vitral-proto) and [`vitral-web`](crates/vitral-web), with the open
protocol documented in [`spec/`](spec).

More: [overview](docs/overview.md) · [architecture](docs/architecture.md) ·
[video](docs/video.md) · [audio](docs/audio.md) · [USB](docs/usb.md) ·
[security](docs/security.md) · [protocol](spec/protocol-v0.md)

<details>
<summary><b>Build from source</b></summary>

<br>

You need a recent stable Rust toolchain. On Linux, also `libxkbcommon-dev`,
`libpipewire-0.3-dev`, `clang`, `libgstreamer1.0-dev`,
`libgstreamer-plugins-base1.0-dev`, `libasound2-dev`, `libgbm-dev`,
`libwayland-dev` and `libxcb1-dev`.

```sh
git clone https://github.com/mirrolabs/vitral
cd vitral
scripts/build-web.sh                # the browser receiver: wasm32 target and wasm-bindgen-cli
cargo run --release --bin vitral    # the application
cargo test --workspace              # the tests
```

Each part on its own, from the terminal: [docs/overview.md](docs/overview.md#running-from-source).
Tests, fuzzing and testing across machines: [docs/testing.md](docs/testing.md).

</details>

<details>
<summary><b>Questions</b></summary>

<br>

**Do I install anything on the phone or tablet?**
No. Only the PC runs Vitral; the device opens a page when it scans the QR code.

**Which computers can share their screen?**
Windows 10 and 11, and Linux with GNOME, KDE Plasma, Sway, Hyprland or Raspberry Pi OS. A Mac works as a
screen, in its browser.

**Does my screen go through a server?**
No. It travels encrypted, straight over your local network or a USB cable.

**Does it need a dummy HDMI plug?**
No. On Windows, Vitral's own display driver adds the screens; on Linux, the desktop adds
them (GNOME, KDE Plasma 6, Sway or Hyprland, in a Wayland session).

**And a small tablet next to a sharp monitor?**
Each device's screen has its own scale: 175 % on a tablet and 150 % on a phone by default,
from 100 to 250 % in the app, where the desktop allows it.

**Is it free?**
Yes. Vitral is open source under the AGPL-3.0, and commercial licenses exist for closed
products.

</details>

## For developers and AI agents

Vitral is a low-latency remote display for the browser, written in Rust: the picture travels
over WebTransport or WebSocket to a WebAssembly receiver, or to a program of your own. Text
arrives pixel-exact, readable by people and vision models alike; only changed regions are
sent, and video only where things move. Input (pointer, keyboard, touch) goes back and is
injected into the desktop, and the protocol is open ([`spec/`](spec)). It suits computer-use
agents that watch and drive a desktop, sandboxes, cloud desktops, kiosks and OEM devices.
The crates, a headless example and a sandbox setup are in
[docs/embedding.md](docs/embedding.md).

## Support Vitral

Vitral is free, with no ads, accounts or tracking. If it helps you, you can buy us a coffee.

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="docs/assets/readme/coffee.svg" alt="Buy us a coffee" height="52"></a>
</p>

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first: it covers the
workflow, the coding standards and the provenance rules. Contributions require accepting the
[Contributor License Agreement](CLA.md), once, with a comment on your first pull request.
Security problems go to [SECURITY.md](SECURITY.md), not to public issues.

## License

The code is free software under the [AGPL-3.0-only](LICENSES/AGPL-3.0-only.txt); the
specification and the documentation are under [CC-BY-4.0](LICENSES/CC-BY-4.0.txt). "Vitral"
and its logo are trademarks of Mirrolabs ([TRADEMARKS.md](TRADEMARKS.md)).

## Commercial licensing

Vitral is free under the AGPL-3.0. Companies that want to use its engine, protocol
implementation or browser receiver in proprietary products, SaaS or cloud services, AI-agent
and computer-use platforms, or OEM devices, without the AGPL's obligations, can get a
commercial license. Details are in [LICENSING.md](LICENSING.md#commercial-licensing);
contact: [hola@mirrolabs.com](mailto:hola@mirrolabs.com).
