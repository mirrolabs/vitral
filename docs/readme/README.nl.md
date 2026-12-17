<!-- SPDX-License-Identifier: CC-BY-4.0 -->
<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../assets/readme/banner-nl-dark.svg">
    <img src="../assets/readme/banner-nl-light.svg" alt="Vitral — Elke telefoon, tablet of browser wordt een extra scherm voor je pc" width="100%">
  </picture>
</h1>

<p align="center"><sub>
  <a href="../../README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.pt.md">Português (Brasil)</a> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <a href="README.it.md">Italiano</a> · <b>Nederlands</b> · <a href="README.pl.md">Polski</a> · <a href="README.ru.md">Русский</a><br>
  <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.hi.md">हिन्दी</a>
</sub></p>

<p align="center">
  Vrij en open source. Niets te installeren op het apparaat.<br>
  <sub>Dit is een vertaling van de <a href="../../README.md">Engelse README</a>; bij verschillen geldt de Engelse.</sub>
</p>

<p align="center">
  <a href="../../LICENSING.md"><img src="../assets/readme/badge-license.svg" alt="Licentie: AGPL-3.0" height="28"></a>
  <a href="#downloaden"><img src="../assets/readme/badge-platforms.svg" alt="Pc: Windows en Linux" height="28"></a>
  <a href="#hoe-het-werkt"><img src="../assets/readme/badge-receiver.svg" alt="Scherm: elke browser" height="28"></a>
  <a href="https://vitral.sh/nl/"><img src="../assets/readme/badge-languages.svg" alt="18 talen" height="28"></a>
</p>

<p align="center">
  <a href="https://vitral.sh/nl/">Website</a> ·
  <a href="#downloaden">Downloaden</a> ·
  <a href="../overview.md">Documentatie</a> ·
  <a href="#steun-vitral">Steunen</a>
</p>

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-nl.svg" alt="Trakteer ons op koffie" height="36"></a>
</p>

<p align="center">
  <img src="../assets/readme/window-moves.gif" alt="Een Linux-bureaublad en een telefoon naast elkaar: een terminalvenster wordt van de monitor gesleept en belandt op de telefoon, de tekst scherp" width="880">
  <br><sub>Een echte opname: een venster gaat van een Linux-bureaublad naar een telefoon die een pagina heeft geopend.</sub>
</p>

## Wat het is

Vitral is vrije, open-source software die van een telefoon, tablet, iPad, oude laptop of
elke browser een tweede monitor maakt voor een Windows- of Linux-pc, via wifi of een
USB-C-kabel. Het apparaat installeert niets: het scant een QR-code en opent een pagina. Elk
apparaat kan het bureaublad uitbreiden of dupliceren, meerdere tegelijk,
met aanraken, toetsenbord en geluid. Tekst komt pixel voor pixel aan, alleen wat beweegt
gaat als video, en de verbinding is end-to-end versleuteld, zonder accounts en zonder cloud.

## Downloaden

| Computer | Pakket |
|---|---|
| **Windows** 10 en 11, x86-64 | `.zip`: pak het uit en open `vitral.exe` |
| **Linux** met GNOME, KDE Plasma, Sway of Hyprland, x86-64 | `.tar.gz`: pak het uit en start `vitral` |
| **Raspberry Pi** 4 en 5 | [Handleiding (in het Engels)](../raspberry-pi.md) |

Te vinden op **[vitral.sh](https://vitral.sh/nl/#download)** of op de
[releasepagina](https://github.com/mirrolabs/vitral/releases). Een Mac werkt als scherm, in
de browser.

## In drie stappen

1. **Open Vitral** op je pc.
2. **Scan de QR-code** die het toont met de telefoon of tablet. De pagina opent in de browser.
3. **Klaar.** Het is een scherm erbij: sleep er vensters naartoe, tik en typ erop.

## Functies

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/features-nl-still.svg">
    <img src="../assets/readme/features-nl.svg" alt="De 12 functies van Vitral, een voor een: Meerdere schermen tegelijk; Pixelexacte tekst; Video alleen waar iets beweegt; Uitbreiden of dupliceren; Aanraken en toetsenbord; Geluid; Wifi of USB-C; Post-kwantum-versleuteling; Geen accounts, geen cloud; 18 talen; Windows en Linux; Elke browser" width="640">
  </picture>
</p>

<details>
<summary>Alle 12 functies</summary>

- **Meerdere schermen tegelijk**: Telefoon, tablet en laptop, elk een eigen monitor.
- **Pixelexacte tekst**: Verliesvrij, pixel voor pixel.
- **Video alleen waar iets beweegt**: Op de GPU; de rest blijft exact.
- **Uitbreiden of dupliceren**: Een eigen scherm of een kopie.
- **Aanraken en toetsenbord**: Tik, scrol en typ.
- **Geluid**: Het pc-geluid op het apparaat.
- **Wifi of USB-C**: Of een kabel, stabieler.
- **Post-kwantum-versleuteling**: Noise, ML-KEM-768 + X25519. Gekoppeld; nooit onversleuteld.
- **Geen accounts, geen cloud**: Direct van pc naar apparaat.
- **18 talen**: App en pagina in jouw taal.
- **Windows en Linux**: Windows 10 en 11, en de gangbare Linux-bureaubladen.
- **Elke browser**: Android, iOS, laptops en tv’s.

</details>

## Hoe het werkt

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/how-nl-still.svg">
    <img src="../assets/readme/how-nl.svg" alt="Schermopname (op de pc) → Wat is er veranderd? niets: Er wordt niets verstuurd; tekst, stilstaande delen: Exacte tegels (verliesvrij); bewegende delen: Videotegels (codec van het systeem) → Versleutelde verbinding (WebTransport · WebSocket) → Wifi of USB-C → Ontvanger in de browser (WebAssembly) → Canvas (op het apparaat)" width="440">
  </picture>
</p>

De pc neemt zijn scherm op en verdeelt het in tegels van 32 bij 32 pixels. Tegels die
steeds veranderen, gaan als video via de codecs van het systeem zelf; al het andere wordt
exact verstuurd en op het apparaat bewaard, zodat een venster dat verschuift daar wordt
gekopieerd in plaats van opnieuw verstuurd. De verbinding is end-to-end versleuteld, en de
ontvanger is Rust gecompileerd naar WebAssembly, dat op een canvas tekent.

De verbinding gebruikt Noise met een hybride post-kwantum-sleuteluitwisseling
(ML-KEM-768 + X25519), waarvan de sleutels van beide afhangen. Dat beschermt de
sleuteluitwisseling tegen ‘harvest now, decrypt later’-aanvallen: verkeer dat vandaag wordt
opgenomen, kan later niet worden ontsleuteld door een kwantumcomputer die alleen X25519
kraakt. Details in [SECURITY.md](../../SECURITY.md#how-vitral-protects-you).

Het protocol is open en beschreven in [`spec/`](../../spec/protocol-v0.md): iedereen kan een
eigen zender of ontvanger schrijven.

<p align="center">
  <img src="../assets/readme/tiles.svg" alt="Een venster beweegt over een raster van tegels van 32 bij 32 pixels: de tegels waar het overheen gaat lichten op als video en worden weer exact zodra het stilstaat" width="880">
</p>

Vitral is ook een engine om in te bouwen: [`vitral-engine`](../../crates/vitral-engine),
[`vitral-proto`](../../crates/vitral-proto) en [`vitral-web`](../../crates/vitral-web), met
het open protocol beschreven in [`spec/`](../../spec).

Meer (in het Engels): [overzicht](../overview.md) · [architectuur](../architecture.md) ·
[video](../video.md) · [audio](../audio.md) · [USB](../usb.md) ·
[beveiliging](../security.md) · [protocol](../../spec/protocol-v0.md)

<details>
<summary><b>Bouwen vanuit de broncode</b></summary>

<br>

Je hebt een recente stabiele Rust-toolchain nodig. Op Linux ook `libxkbcommon-dev`,
`libpipewire-0.3-dev`, `clang`, `libgstreamer1.0-dev`,
`libgstreamer-plugins-base1.0-dev`, `libasound2-dev`, `libgbm-dev`,
`libwayland-dev` en `libxcb1-dev`.

```sh
git clone https://github.com/mirrolabs/vitral
cd vitral
scripts/build-web.sh                # the browser receiver: wasm32 target and wasm-bindgen-cli
cargo run --release --bin vitral    # the application
cargo test --workspace              # the tests
```

Elk onderdeel apart, vanuit de terminal: [docs/overview.md](../overview.md#running-from-source).
Tests, fuzzing en testen over meerdere machines: [docs/testing.md](../testing.md).

</details>

<details>
<summary><b>Vragen</b></summary>

<br>

**Moet ik iets installeren op de telefoon of tablet?**
Nee. Alleen de pc draait Vitral; het apparaat opent een pagina als het de QR-code scant.

**Welke computers kunnen hun scherm delen?**
Windows 10 en 11, en Linux met GNOME, KDE Plasma, Sway, Hyprland of Raspberry Pi OS. Een Mac werkt als
scherm, in de browser.

**Gaat mijn scherm via een server?**
Nee. Het gaat versleuteld, rechtstreeks over je lokale netwerk of een USB-kabel.

**Heb ik een dummy-HDMI-stekker nodig?**
Nee. Op Windows voegt Vitrals eigen beeldschermdriver de schermen toe; op Linux doet de
desktop dat (GNOME, KDE Plasma 6, Sway of Hyprland, in een Wayland-sessie).

**En een kleine tablet naast een scherpe monitor?**
Het scherm van elk apparaat heeft zijn eigen schaal: standaard 175 % op een tablet en 150 %
op een telefoon, van 100 tot 250 % in de app, waar de desktop het toelaat.

**Is het gratis?**
Ja. Vitral is open source onder de AGPL-3.0, en voor gesloten producten zijn er commerciële
licenties.

</details>

## Voor ontwikkelaars en AI-agents

Vitral is een remote display met lage latentie voor de browser, geschreven in Rust: het
beeld gaat via WebTransport of WebSocket naar een WebAssembly-ontvanger, of naar een eigen
programma. Tekst komt pixelexact aan, leesbaar voor mensen en voor vision-modellen; alleen
gewijzigde gebieden worden verstuurd, en video alleen waar iets beweegt. Invoer (aanwijzer,
toetsenbord, aanraking) gaat terug en wordt in het bureaublad geïnjecteerd, en het protocol
is open ([`spec/`](../../spec)). Het past bij computer-use-agents die een bureaublad
bekijken en besturen, sandboxes, clouddesktops, kiosken en OEM-apparaten. De crates, een
headless voorbeeld en een sandbox-opzet staan in [docs/embedding.md](../embedding.md) (in
het Engels).

## Steun Vitral

Vitral is gratis, zonder advertenties, accounts of tracking. Heb je er iets aan, dan kun je ons op koffie trakteren.

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-nl.svg" alt="Trakteer ons op koffie" height="52"></a>
</p>

## Bijdragen

Bijdragen zijn welkom. Lees eerst [CONTRIBUTING.md](../../CONTRIBUTING.md) (in het Engels):
het beschrijft de werkwijze, de codeerstandaarden en de herkomstregels. Wie bijdraagt,
aanvaardt eenmalig de [Contributor License Agreement](../../CLA.md) (in het Engels), met een
opmerking bij de eerste pull request. Beveiligingsproblemen gaan via
[SECURITY.md](../../SECURITY.md), niet via openbare issues.

## Licentie

De code is vrije software onder de [AGPL-3.0-only](../../LICENSES/AGPL-3.0-only.txt); de
specificatie en de documentatie vallen onder [CC-BY-4.0](../../LICENSES/CC-BY-4.0.txt).
"Vitral" en het logo zijn merken van Mirrolabs ([TRADEMARKS.md](../../TRADEMARKS.md)).

## Commerciële licentie

Vitral is gratis onder de AGPL-3.0. Bedrijven die de engine, de protocolimplementatie of de
browserontvanger willen gebruiken in propriëtaire producten, SaaS- of clouddiensten,
platforms voor AI-agents en computer use, of OEM-apparaten, zonder de verplichtingen van de
AGPL, kunnen een commerciële licentie krijgen. Details in
[LICENSING.md](../../LICENSING.md#commercial-licensing) (in het Engels); contact:
[hola@mirrolabs.com](mailto:hola@mirrolabs.com).
