<!-- SPDX-License-Identifier: CC-BY-4.0 -->
<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../assets/readme/banner-it-dark.svg">
    <img src="../assets/readme/banner-it-light.svg" alt="Vitral — Qualsiasi telefono, tablet o browser diventa un altro schermo per il tuo PC" width="100%">
  </picture>
</h1>

<p align="center"><sub>
  <a href="../../README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.pt.md">Português (Brasil)</a> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <b>Italiano</b> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.ru.md">Русский</a><br>
  <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.hi.md">हिन्दी</a>
</sub></p>

<p align="center">
  Libero e open source. Niente da installare sul dispositivo.<br>
  <sub>Questa è una traduzione del <a href="../../README.md">README in inglese</a>; in caso di differenze, vale quello inglese.</sub>
</p>

<p align="center">
  <a href="../../LICENSING.md"><img src="../assets/readme/badge-license.svg" alt="Licenza: AGPL-3.0" height="28"></a>
  <a href="#scarica"><img src="../assets/readme/badge-platforms.svg" alt="PC: Windows e Linux" height="28"></a>
  <a href="#come-funziona"><img src="../assets/readme/badge-receiver.svg" alt="Schermo: qualsiasi browser" height="28"></a>
  <a href="https://vitral.sh/it/"><img src="../assets/readme/badge-languages.svg" alt="18 lingue" height="28"></a>
</p>

<p align="center">
  <a href="https://vitral.sh/it/">Sito web</a> ·
  <a href="#scarica">Scarica</a> ·
  <a href="../overview.md">Documentazione</a> ·
  <a href="#sostieni-vitral">Sostieni</a>
</p>

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-it.svg" alt="Offrici un caffè" height="36"></a>
</p>

<p align="center">
  <img src="../assets/readme/window-moves.gif" alt="Un desktop Linux e un telefono affiancati: una finestra del terminale viene trascinata fuori dal monitor e arriva sul telefono, con il testo nitido" width="880">
  <br><sub>Una registrazione reale: una finestra passa da un desktop Linux a un telefono che ha aperto una pagina.</sub>
</p>

## Che cos’è

Vitral è software libero e open source che trasforma un telefono, un tablet, un iPad, un
vecchio portatile o qualsiasi browser in un secondo monitor per un PC Windows o Linux, via
Wi-Fi o con un cavo USB-C. Il dispositivo non installa nulla: inquadra un codice QR e apre
una pagina. Ogni dispositivo può estendere il desktop o duplicarlo, più di uno alla volta
, con tocco, tastiera e audio. Il testo arriva pixel per pixel, solo
ciò che si muove viaggia come video, e il collegamento è cifrato end-to-end, senza account e
senza cloud.

## Scarica

| Computer | Pacchetto |
|---|---|
| **Windows** 10 e 11, x86-64 | `.zip`: estrailo e apri `vitral.exe` |
| **Linux** con GNOME, KDE Plasma, Sway o Hyprland, x86-64 | `.tar.gz`: estrailo ed esegui `vitral` |
| **Raspberry Pi** 4 e 5 | [Guida (in inglese)](../raspberry-pi.md) |

Li trovi su **[vitral.sh](https://vitral.sh/it/#download)** o nella
[pagina delle release](https://github.com/mirrolabs/vitral/releases). Un Mac funziona come
schermo, nel suo browser.

## Usalo in tre passaggi

1. **Apri Vitral** sul tuo PC.
2. **Inquadra il codice QR** che mostra con il telefono o il tablet. La pagina si apre nel suo browser.
3. **Fatto.** È uno schermo in più: trascinaci le finestre, tocca e scrivi da lì.

## Funzioni

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/features-it-still.svg">
    <img src="../assets/readme/features-it.svg" alt="Le 12 funzioni di Vitral, una dopo l’altra: Più schermi insieme; Testo esatto al pixel; Video solo dove qualcosa si muove; Estendi o duplica; Tocco e tastiera; Audio; Wi-Fi o USB-C; Cifratura post-quantistica; Niente account, niente cloud; 18 lingue; Windows e Linux; Qualsiasi browser" width="640">
  </picture>
</p>

<details>
<summary>Tutte le 12 funzioni</summary>

- **Più schermi insieme**: Telefono, tablet e portatile, ciascuno un monitor a sé.
- **Testo esatto al pixel**: Senza perdita, pixel per pixel.
- **Video solo dove qualcosa si muove**: Sulla GPU; il resto resta esatto.
- **Estendi o duplica**: Uno schermo suo o una copia.
- **Tocco e tastiera**: Tocca, scorri e scrivi.
- **Audio**: L’audio del PC sul dispositivo.
- **Wi-Fi o USB-C**: O un cavo, per più stabilità.
- **Cifratura post-quantistica**: Noise, ML-KEM-768 + X25519. Abbinati prima; mai in chiaro.
- **Niente account, niente cloud**: Dal tuo PC dritto al dispositivo.
- **18 lingue**: L’app e la pagina parlano la tua.
- **Windows e Linux**: Windows 10 e 11, e i principali desktop Linux.
- **Qualsiasi browser**: Android, iOS, portatili e TV.

</details>

## Come funziona

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/how-it-still.svg">
    <img src="../assets/readme/how-it.svg" alt="Cattura dello schermo (sul PC) → Che cosa è cambiato? niente: Non si invia nulla; testo, aree ferme: Tessere esatte (senza perdita); aree in movimento: Tessere video (codec del sistema) → Collegamento cifrato (WebTransport · WebSocket) → Wi-Fi o USB-C → Ricevitore nel browser (WebAssembly) → Canvas (sul dispositivo)" width="440">
  </picture>
</p>

Il PC registra il suo schermo e lo divide in tessere di 32 per 32 pixel. Le tessere che
continuano a cambiare viaggiano come video con i codec del sistema; tutto il resto viene
inviato esatto e conservato sul dispositivo, così una finestra che si sposta viene copiata lì
invece di essere inviata di nuovo. Il collegamento è cifrato end-to-end, e il ricevitore è
Rust compilato in WebAssembly che disegna su un canvas.

Il collegamento usa Noise con uno scambio di chiavi ibrido post-quantistico
(ML-KEM-768 + X25519), le cui chiavi dipendono da entrambi. Questo protegge lo scambio di
chiavi dagli attacchi “harvest now, decrypt later”: il traffico registrato oggi non potrà
essere decifrato in futuro da un computer quantistico che violi solo X25519. Dettagli in
[SECURITY.md](../../SECURITY.md#how-vitral-protects-you).

Il protocollo è aperto e documentato in [`spec/`](../../spec/protocol-v0.md): chiunque può
scrivere un proprio trasmettitore o ricevitore.

<p align="center">
  <img src="../assets/readme/tiles.svg" alt="Una finestra si muove su una griglia di tessere di 32 per 32 pixel: le tessere su cui passa si accendono come video e, quando si ferma, tornano esatte" width="880">
</p>

Vitral è anche un motore da integrare: [`vitral-engine`](../../crates/vitral-engine),
[`vitral-proto`](../../crates/vitral-proto) e [`vitral-web`](../../crates/vitral-web), con
il protocollo aperto documentato in [`spec/`](../../spec).

Altro (in inglese): [panoramica](../overview.md) · [architettura](../architecture.md) ·
[video](../video.md) · [audio](../audio.md) · [USB](../usb.md) ·
[sicurezza](../security.md) · [protocollo](../../spec/protocol-v0.md)

<details>
<summary><b>Compilare dai sorgenti</b></summary>

<br>

Serve una toolchain Rust stabile recente. Su Linux, anche `libxkbcommon-dev`,
`libpipewire-0.3-dev`, `clang`, `libgstreamer1.0-dev`,
`libgstreamer-plugins-base1.0-dev`, `libasound2-dev`, `libgbm-dev`,
`libwayland-dev` e `libxcb1-dev`.

```sh
git clone https://github.com/mirrolabs/vitral
cd vitral
scripts/build-web.sh                # the browser receiver: wasm32 target and wasm-bindgen-cli
cargo run --release --bin vitral    # the application
cargo test --workspace              # the tests
```

Ogni parte da sola, dal terminale: [docs/overview.md](../overview.md#running-from-source).
Test, fuzzing e test tra più macchine: [docs/testing.md](../testing.md).

</details>

<details>
<summary><b>Domande</b></summary>

<br>

**Devo installare qualcosa sul telefono o sul tablet?**
No. Solo il PC esegue Vitral; il dispositivo apre una pagina quando inquadra il codice QR.

**Quali computer possono condividere lo schermo?**
Windows 10 e 11, e Linux con GNOME, KDE Plasma, Sway, Hyprland o Raspberry Pi OS. Un Mac funziona come
schermo, nel suo browser.

**Il mio schermo passa da un server?**
No. Viaggia cifrato, direttamente sulla tua rete locale o su un cavo USB.

**Serve un finto adattatore HDMI (dummy plug)?**
No. Su Windows è il driver video di Vitral ad aggiungere gli schermi; su Linux li aggiunge
il desktop (GNOME, KDE Plasma 6, Sway o Hyprland, in una sessione Wayland).

**E un piccolo tablet accanto a un monitor ad alta risoluzione?**
Lo schermo di ogni dispositivo ha la sua scala: 175 % su un tablet e 150 % su un telefono
per impostazione predefinita, da 100 a 250 % nell’app, dove il desktop lo consente.

**È gratis?**
Sì. Vitral è open source sotto AGPL-3.0, ed esistono licenze commerciali per prodotti chiusi.

</details>

## Per sviluppatori e agenti IA

Vitral è un display remoto a bassa latenza per il browser, scritto in Rust: l’immagine
viaggia su WebTransport o WebSocket fino a un ricevitore WebAssembly, o fino a un tuo
programma. Il testo arriva esatto al pixel, leggibile da persone e modelli di visione; si
inviano solo le aree che cambiano, e video solo dove qualcosa si muove. L’input (puntatore,
tastiera, tocco) torna indietro ed è iniettato nel desktop, e il protocollo è aperto
([`spec/`](../../spec)). È adatto ad agenti di computer use che osservano e guidano un
desktop, sandbox, desktop nel cloud, chioschi e dispositivi OEM. I crate, un esempio
headless e come preparare una sandbox sono in [docs/embedding.md](../embedding.md) (in
inglese).

## Sostieni Vitral

Vitral è gratuito, senza pubblicità, account o tracciamento. Se ti è utile, puoi offrirci un caffè.

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-it.svg" alt="Offrici un caffè" height="52"></a>
</p>

## Contribuire

I contributi sono benvenuti. Leggi prima [CONTRIBUTING.md](../../CONTRIBUTING.md) (in
inglese): descrive il flusso di lavoro, gli standard del codice e le regole di provenienza.
Per contribuire bisogna accettare il [Contributor License Agreement](../../CLA.md) (in
inglese), una sola volta, con un commento nella tua prima pull request. I problemi di
sicurezza vanno segnalati tramite [SECURITY.md](../../SECURITY.md), non in issue pubbliche.

## Licenza

Il codice è software libero sotto [AGPL-3.0-only](../../LICENSES/AGPL-3.0-only.txt); la
specifica e la documentazione sono sotto [CC-BY-4.0](../../LICENSES/CC-BY-4.0.txt). «Vitral»
e il suo logo sono marchi di Mirrolabs ([TRADEMARKS.md](../../TRADEMARKS.md)).

## Licenza commerciale

Vitral è gratuito sotto AGPL-3.0. Le aziende che vogliono usare il suo motore, la sua
implementazione del protocollo o il suo ricevitore per browser in prodotti proprietari,
servizi SaaS o cloud, piattaforme di agenti IA e di computer use, o dispositivi OEM, senza
gli obblighi dell’AGPL, possono ottenere una licenza commerciale. Dettagli in
[LICENSING.md](../../LICENSING.md#commercial-licensing) (in inglese); contatto:
[hola@mirrolabs.com](mailto:hola@mirrolabs.com).
