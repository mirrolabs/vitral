<!-- SPDX-License-Identifier: CC-BY-4.0 -->
<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../assets/readme/banner-de-dark.svg">
    <img src="../assets/readme/banner-de-light.svg" alt="Vitral — Jedes Smartphone, Tablet oder jeder Browser wird zu einem weiteren Bildschirm für deinen PC" width="100%">
  </picture>
</h1>

<p align="center"><sub>
  <a href="../../README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.pt.md">Português (Brasil)</a> · <a href="README.fr.md">Français</a> · <b>Deutsch</b> · <a href="README.it.md">Italiano</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.ru.md">Русский</a><br>
  <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.hi.md">हिन्दी</a>
</sub></p>

<p align="center">
  Frei und quelloffen. Auf dem Gerät wird nichts installiert.<br>
  <sub>Dies ist eine Übersetzung der <a href="../../README.md">englischen README</a>; bei Abweichungen gilt die englische Fassung.</sub>
</p>

<p align="center">
  <a href="../../LICENSING.md"><img src="../assets/readme/badge-license.svg" alt="Lizenz: AGPL-3.0" height="28"></a>
  <a href="#download"><img src="../assets/readme/badge-platforms.svg" alt="PC: Windows und Linux" height="28"></a>
  <a href="#so-funktioniert-es"><img src="../assets/readme/badge-receiver.svg" alt="Bildschirm: jeder Browser" height="28"></a>
  <a href="https://vitral.sh/de/"><img src="../assets/readme/badge-languages.svg" alt="18 Sprachen" height="28"></a>
</p>

<p align="center">
  <a href="https://vitral.sh/de/">Website</a> ·
  <a href="#download">Download</a> ·
  <a href="../overview.md">Dokumentation</a> ·
  <a href="#vitral-unterstützen">Unterstützen</a>
</p>

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-de.svg" alt="Spendier uns einen Kaffee" height="36"></a>
</p>

<p align="center">
  <img src="../assets/readme/window-moves.gif" alt="Ein Linux-Desktop und ein Smartphone nebeneinander: Ein Terminalfenster wird vom Monitor gezogen und landet auf dem Smartphone, der Text bleibt scharf" width="880">
  <br><sub>Eine echte Aufnahme: Ein Fenster wandert von einem Linux-Desktop auf ein Smartphone, das eine Seite geöffnet hat.</sub>
</p>

## Was es ist

Vitral ist freie, quelloffene Software, die ein Smartphone, Tablet, iPad, einen alten Laptop
oder jeden Browser zum zweiten Monitor für einen Windows- oder Linux-PC macht, per WLAN oder
USB-C-Kabel. Auf dem Gerät wird nichts installiert: Es scannt einen QR-Code und öffnet eine
Seite. Jedes Gerät kann den Desktop erweitern oder spiegeln, mehrere gleichzeitig, mit Touch, Tastatur und Ton. Text kommt Pixel für Pixel an, nur was sich
bewegt, wird als Video übertragen, und die Verbindung ist Ende-zu-Ende-verschlüsselt, ohne
Konten und ohne Cloud.

## Download

| Computer | Paket |
|---|---|
| **Windows** 10 und 11, x86-64 | `.zip`: entpacken und `vitral.exe` öffnen |
| **Linux** mit GNOME, KDE Plasma, Sway oder Hyprland, x86-64 | `.tar.gz`: entpacken und `vitral` starten |
| **Raspberry Pi** 4 und 5 | [Anleitung (auf Englisch)](../raspberry-pi.md) |

Erhältlich auf **[vitral.sh](https://vitral.sh/de/#download)** oder auf der
[Release-Seite](https://github.com/mirrolabs/vitral/releases). Ein Mac funktioniert als
Bildschirm, im Browser.

## In drei Schritten

1. **Öffne Vitral** auf deinem PC.
2. **Scanne den QR-Code**, den es anzeigt, mit dem Smartphone oder Tablet. Die Seite öffnet sich im Browser.
3. **Fertig.** Es ist ein Bildschirm mehr: Zieh Fenster hinüber, tippe und schreibe darauf.

## Funktionen

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/features-de-still.svg">
    <img src="../assets/readme/features-de.svg" alt="Die 12 Funktionen von Vitral, eine nach der anderen: Mehrere Bildschirme gleichzeitig; Pixelgenauer Text; Video nur, wo sich etwas bewegt; Erweitern oder spiegeln; Touch und Tastatur; Ton; WLAN oder USB-C; Post-Quanten-Verschlüsselung; Kein Konto, keine Cloud; 18 Sprachen; Windows und Linux; Jeder Browser" width="640">
  </picture>
</p>

<details>
<summary>Alle 12 Funktionen</summary>

- **Mehrere Bildschirme gleichzeitig**: Smartphone, Tablet und Laptop, jedes ein eigener Monitor.
- **Pixelgenauer Text**: Verlustfrei, Pixel für Pixel.
- **Video nur, wo sich etwas bewegt**: Auf der GPU; der Rest exakt.
- **Erweitern oder spiegeln**: Eigener Bildschirm oder Kopie.
- **Touch und Tastatur**: Tippen, scrollen und schreiben.
- **Ton**: Der Ton des PCs auf dem Gerät.
- **WLAN oder USB-C**: Oder per Kabel, noch stabiler.
- **Post-Quanten-Verschlüsselung**: Noise, ML-KEM-768 + X25519. Gekoppelt; nie unverschlüsselt.
- **Kein Konto, keine Cloud**: Direkt vom PC zum Gerät.
- **18 Sprachen**: App und Seite sprechen deine.
- **Windows und Linux**: Windows 10 und 11 sowie die gängigen Linux-Desktops.
- **Jeder Browser**: Android, iOS, Laptops und TVs.

</details>

## So funktioniert es

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/how-de-still.svg">
    <img src="../assets/readme/how-de.svg" alt="Bildschirmaufnahme (auf dem PC) → Was hat sich geändert? nichts: Es wird nichts gesendet; Text, ruhende Bereiche: Exakte Kacheln (verlustfrei); bewegte Bereiche: Video-Kacheln (Codec des Systems) → Verschlüsselte Verbindung (WebTransport · WebSocket) → WLAN oder USB-C → Empfänger im Browser (WebAssembly) → Canvas (auf dem Gerät)" width="440">
  </picture>
</p>

Der PC nimmt seinen Bildschirm auf und teilt ihn in Kacheln von 32 mal 32 Pixeln. Kacheln,
die sich ständig ändern, gehen als Video über die Codecs des Systems; alles andere wird
exakt gesendet und auf dem Gerät aufbewahrt, sodass ein bewegtes Fenster dort kopiert
statt neu gesendet wird. Die Verbindung ist Ende-zu-Ende-verschlüsselt, und der Empfänger
ist nach WebAssembly kompiliertes Rust, das auf ein Canvas zeichnet.

Die Verbindung nutzt Noise mit einem hybriden Post-Quanten-Schlüsselaustausch
(ML-KEM-768 + X25519), dessen Schlüssel von beiden abhängen. Das schützt den
Schlüsselaustausch vor „Harvest now, decrypt later“-Angriffen: Heute aufgezeichneter Verkehr
lässt sich später nicht von einem Quantencomputer entschlüsseln, der nur X25519 bricht.
Details in [SECURITY.md](../../SECURITY.md#how-vitral-protects-you).

Das Protokoll ist offen und in [`spec/`](../../spec/protocol-v0.md) dokumentiert: Jeder kann
einen eigenen Sender oder Empfänger schreiben.

<p align="center">
  <img src="../assets/readme/tiles.svg" alt="Ein Fenster bewegt sich über ein Raster aus Kacheln von 32 mal 32 Pixeln: Die überstrichenen Kacheln leuchten als Video auf und werden wieder exakt, sobald es ruht" width="880">
</p>

Vitral ist auch eine einbettbare Engine: [`vitral-engine`](../../crates/vitral-engine),
[`vitral-proto`](../../crates/vitral-proto) und [`vitral-web`](../../crates/vitral-web); das
offene Protokoll ist in [`spec/`](../../spec) dokumentiert.

Mehr (auf Englisch): [Überblick](../overview.md) · [Architektur](../architecture.md) ·
[Video](../video.md) · [Audio](../audio.md) · [USB](../usb.md) ·
[Sicherheit](../security.md) · [Protokoll](../../spec/protocol-v0.md)

<details>
<summary><b>Aus dem Quellcode bauen</b></summary>

<br>

Du brauchst eine aktuelle stabile Rust-Toolchain. Unter Linux außerdem `libxkbcommon-dev`,
`libpipewire-0.3-dev`, `clang`, `libgstreamer1.0-dev`,
`libgstreamer-plugins-base1.0-dev`, `libasound2-dev`, `libgbm-dev`,
`libwayland-dev` und `libxcb1-dev`.

```sh
git clone https://github.com/mirrolabs/vitral
cd vitral
scripts/build-web.sh                # the browser receiver: wasm32 target and wasm-bindgen-cli
cargo run --release --bin vitral    # the application
cargo test --workspace              # the tests
```

Jeder Teil einzeln, aus dem Terminal: [docs/overview.md](../overview.md#running-from-source).
Tests, Fuzzing und Tests über mehrere Rechner: [docs/testing.md](../testing.md).

</details>

<details>
<summary><b>Fragen</b></summary>

<br>

**Muss ich auf dem Smartphone oder Tablet etwas installieren?**
Nein. Nur der PC führt Vitral aus; das Gerät öffnet eine Seite, wenn es den QR-Code scannt.

**Welche Computer können ihren Bildschirm teilen?**
Windows 10 und 11 sowie Linux mit GNOME, KDE Plasma, Sway, Hyprland oder Raspberry Pi OS. Ein Mac
funktioniert als Bildschirm, im Browser.

**Läuft mein Bildschirm über einen Server?**
Nein. Er reist verschlüsselt, direkt über dein lokales Netz oder ein USB-Kabel.

**Brauche ich einen HDMI-Dummy-Stecker?**
Nein. Unter Windows fügt Vitrals eigener Anzeigetreiber die Bildschirme hinzu; unter Linux
der Desktop (GNOME, KDE Plasma 6, Sway oder Hyprland, in einer Wayland-Sitzung).

**Und ein kleines Tablet neben einem hochauflösenden Monitor?**
Jeder Bildschirm eines Geräts hat seine eigene Skalierung: standardmäßig 175 % auf einem
Tablet und 150 % auf einem Smartphone, in der App von 100 bis 250 %, wo der Desktop es zulässt.

**Ist es kostenlos?**
Ja. Vitral ist Open Source unter der AGPL-3.0, und für geschlossene Produkte gibt es
kommerzielle Lizenzen.

</details>

## Für Entwickler und KI-Agenten

Vitral ist ein Remote-Display mit niedriger Latenz für den Browser, geschrieben in Rust: Das
Bild kommt über WebTransport oder WebSocket zu einem WebAssembly-Empfänger oder zu einem
eigenen Programm. Text kommt pixelgenau an, lesbar für Menschen wie für Vision-Modelle;
gesendet werden nur geänderte Bereiche, und Video nur, wo sich etwas bewegt. Eingaben
(Zeiger, Tastatur, Touch) gehen zurück und werden in den Desktop eingespeist, und das
Protokoll ist offen ([`spec/`](../../spec)). Es passt für Computer-Use-Agenten, die einen
Desktop sehen und steuern, für Sandboxes, Cloud-Desktops, Kiosks und OEM-Geräte. Die Crates,
ein Headless-Beispiel und ein Sandbox-Aufbau stehen in [docs/embedding.md](../embedding.md)
(auf Englisch).

## Vitral unterstützen

Vitral ist kostenlos, ohne Werbung, Konten oder Tracking. Wenn es dir hilft, kannst du uns einen Kaffee spendieren.

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-de.svg" alt="Spendier uns einen Kaffee" height="52"></a>
</p>

## Mitwirken

Beiträge sind willkommen. Lies zuerst [CONTRIBUTING.md](../../CONTRIBUTING.md) (auf
Englisch): Es beschreibt den Arbeitsablauf, die Code-Standards und die Herkunftsregeln.
Beiträge setzen voraus, dass du einmalig das [Contributor License Agreement](../../CLA.md)
(auf Englisch) annimmst, mit einem Kommentar in deinem ersten Pull Request.
Sicherheitsprobleme gehen über [SECURITY.md](../../SECURITY.md), nicht über öffentliche
Issues.

## Lizenz

Der Code ist freie Software unter der [AGPL-3.0-only](../../LICENSES/AGPL-3.0-only.txt);
Spezifikation und Dokumentation stehen unter [CC-BY-4.0](../../LICENSES/CC-BY-4.0.txt).
„Vitral“ und sein Logo sind Marken von Mirrolabs ([TRADEMARKS.md](../../TRADEMARKS.md)).

## Kommerzielle Lizenz

Vitral ist unter der AGPL-3.0 kostenlos. Unternehmen, die seine Engine, seine
Protokollimplementierung oder seinen Browser-Empfänger in proprietären Produkten, SaaS- oder
Cloud-Diensten, Plattformen für KI-Agenten und Computer Use oder OEM-Geräten ohne die
Pflichten der AGPL nutzen möchten, können eine kommerzielle Lizenz erhalten. Details in
[LICENSING.md](../../LICENSING.md#commercial-licensing) (auf Englisch); Kontakt:
[hola@mirrolabs.com](mailto:hola@mirrolabs.com).
