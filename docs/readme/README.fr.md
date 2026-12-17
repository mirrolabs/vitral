<!-- SPDX-License-Identifier: CC-BY-4.0 -->
<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../assets/readme/banner-fr-dark.svg">
    <img src="../assets/readme/banner-fr-light.svg" alt="Vitral — N’importe quel téléphone, tablette ou navigateur devient un écran de plus pour votre PC" width="100%">
  </picture>
</h1>

<p align="center"><sub>
  <a href="../../README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.pt.md">Português (Brasil)</a> · <b>Français</b> · <a href="README.de.md">Deutsch</a> · <a href="README.it.md">Italiano</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.ru.md">Русский</a><br>
  <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.hi.md">हिन्दी</a>
</sub></p>

<p align="center">
  Libre et open source. Rien à installer sur l’appareil.<br>
  <sub>Ceci est une traduction du <a href="../../README.md">README en anglais</a> ; en cas de différence, la version anglaise fait foi.</sub>
</p>

<p align="center">
  <a href="../../LICENSING.md"><img src="../assets/readme/badge-license.svg" alt="Licence : AGPL-3.0" height="28"></a>
  <a href="#télécharger"><img src="../assets/readme/badge-platforms.svg" alt="PC : Windows et Linux" height="28"></a>
  <a href="#fonctionnement"><img src="../assets/readme/badge-receiver.svg" alt="Écran : n’importe quel navigateur" height="28"></a>
  <a href="https://vitral.sh/fr/"><img src="../assets/readme/badge-languages.svg" alt="18 langues" height="28"></a>
</p>

<p align="center">
  <a href="https://vitral.sh/fr/">Site web</a> ·
  <a href="#télécharger">Télécharger</a> ·
  <a href="../overview.md">Documentation</a> ·
  <a href="#soutenir-vitral">Soutenir</a>
</p>

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-fr.svg" alt="Offrez-nous un café" height="36"></a>
</p>

<p align="center">
  <img src="../assets/readme/window-moves.gif" alt="Un bureau Linux et un téléphone côte à côte : une fenêtre de terminal quitte le moniteur et arrive sur le téléphone, son texte net" width="880">
  <br><sub>Un enregistrement réel : une fenêtre passe d’un bureau Linux à un téléphone qui a ouvert une page.</sub>
</p>

## Ce que c’est

Vitral est un logiciel libre et open source qui transforme un téléphone, une tablette, un
iPad, un vieil ordinateur portable ou n’importe quel navigateur en second moniteur pour un
PC Windows ou Linux, en Wi-Fi ou par câble USB-C. L’appareil n’installe rien : il scanne un
code QR et ouvre une page. Chaque appareil peut étendre le bureau ou le dupliquer, plusieurs
à la fois, avec tactile, clavier et son. Le texte arrive pixel par
pixel, seul ce qui bouge passe en vidéo, et la liaison est chiffrée de bout en bout, sans
compte ni cloud.

## Télécharger

| Ordinateur | Paquet |
|---|---|
| **Windows** 10 et 11, x86-64 | `.zip` : décompressez-le et ouvrez `vitral.exe` |
| **Linux** avec GNOME, KDE Plasma, Sway ou Hyprland, x86-64 | `.tar.gz` : décompressez-le et lancez `vitral` |
| **Raspberry Pi** 4 et 5 | [Guide (en anglais)](../raspberry-pi.md) |

Disponibles sur **[vitral.sh](https://vitral.sh/fr/#download)** ou sur la
[page des versions](https://github.com/mirrolabs/vitral/releases). Un Mac sert d’écran, dans
son navigateur.

## En trois étapes

1. **Ouvrez Vitral** sur votre PC.
2. **Scannez le code QR** affiché avec le téléphone ou la tablette. La page s’ouvre dans son navigateur.
3. **C’est prêt.** C’est un écran de plus : glissez-y des fenêtres, touchez-le et tapez dessus.

## Fonctionnalités

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/features-fr-still.svg">
    <img src="../assets/readme/features-fr.svg" alt="Les 12 fonctionnalités de Vitral, l’une après l’autre: Plusieurs écrans à la fois; Texte exact au pixel; De la vidéo seulement là où ça bouge; Étendre ou dupliquer; Tactile et clavier; Son; Wi-Fi ou USB-C; Chiffrement post-quantique; Sans compte, sans cloud; 18 langues; Windows et Linux; N’importe quel navigateur" width="640">
  </picture>
</p>

<details>
<summary>Les 12 fonctionnalités</summary>

- **Plusieurs écrans à la fois** : Téléphone, tablette et portable, chacun son propre moniteur.
- **Texte exact au pixel** : Sans perte, pixel par pixel.
- **De la vidéo seulement là où ça bouge** : Sur le GPU ; le reste reste exact.
- **Étendre ou dupliquer** : Son propre écran, ou une copie.
- **Tactile et clavier** : Touchez, faites défiler, tapez.
- **Son** : Le son du PC sur l’appareil.
- **Wi-Fi ou USB-C** : Ou un câble, plus stable.
- **Chiffrement post-quantique** : Noise, ML-KEM-768 + X25519. Associés ; jamais en clair.
- **Sans compte, sans cloud** : Du PC à l’appareil, en direct.
- **18 langues** : L’app et la page parlent la vôtre.
- **Windows et Linux** : Windows 10 et 11, et les principaux bureaux Linux.
- **N’importe quel navigateur** : Android, iOS, portables et TV.

</details>

## Fonctionnement

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/how-fr-still.svg">
    <img src="../assets/readme/how-fr.svg" alt="Capture d’écran (sur le PC) → Qu’est-ce qui a changé ? rien: Rien n’est envoyé; texte, zones immobiles: Tuiles exactes (sans perte); zones en mouvement: Tuiles vidéo (codec du système) → Liaison chiffrée (WebTransport · WebSocket) → Wi-Fi ou USB-C → Récepteur dans le navigateur (WebAssembly) → Canvas (sur l’appareil)" width="440">
  </picture>
</p>

Le PC enregistre son écran et le découpe en tuiles de 32 sur 32 pixels. Les tuiles qui
changent sans cesse passent en vidéo par les codecs du système ; tout le reste est envoyé
exact et conservé sur l’appareil, si bien qu’une fenêtre déplacée y est copiée au lieu
d’être renvoyée. La liaison est chiffrée de bout en bout, et le récepteur est du Rust
compilé en WebAssembly, qui dessine sur un canvas.

La liaison utilise Noise avec un échange de clés hybride post-quantique (ML-KEM-768 + X25519),
dont les clés dépendent des deux. Cela protège l’échange de clés contre les attaques « stocker
maintenant, déchiffrer plus tard » : le trafic enregistré aujourd’hui ne pourra pas être
déchiffré plus tard par un ordinateur quantique qui casserait X25519 seul. Détails dans
[SECURITY.md](../../SECURITY.md#how-vitral-protects-you).

Le protocole est ouvert et documenté dans [`spec/`](../../spec/protocol-v0.md) : chacun peut
écrire son propre émetteur ou récepteur.

<p align="center">
  <img src="../assets/readme/tiles.svg" alt="Une fenêtre se déplace sur une grille de tuiles de 32 sur 32 pixels : les tuiles qu’elle survole s’allument en vidéo et, une fois qu’elle s’arrête, redeviennent exactes" width="880">
</p>

Vitral est aussi un moteur intégrable : [`vitral-engine`](../../crates/vitral-engine),
[`vitral-proto`](../../crates/vitral-proto) et [`vitral-web`](../../crates/vitral-web), avec
le protocole ouvert documenté dans [`spec/`](../../spec).

Plus (en anglais) : [vue d’ensemble](../overview.md) · [architecture](../architecture.md) ·
[vidéo](../video.md) · [audio](../audio.md) · [USB](../usb.md) ·
[sécurité](../security.md) · [protocole](../../spec/protocol-v0.md)

<details>
<summary><b>Compiler depuis les sources</b></summary>

<br>

Il vous faut une chaîne d’outils Rust stable récente. Sous Linux, aussi `libxkbcommon-dev`,
`libpipewire-0.3-dev`, `clang`, `libgstreamer1.0-dev`,
`libgstreamer-plugins-base1.0-dev`, `libasound2-dev`, `libgbm-dev`,
`libwayland-dev` et `libxcb1-dev`.

```sh
git clone https://github.com/mirrolabs/vitral
cd vitral
scripts/build-web.sh                # the browser receiver: wasm32 target and wasm-bindgen-cli
cargo run --release --bin vitral    # the application
cargo test --workspace              # the tests
```

Chaque partie séparément, depuis le terminal : [docs/overview.md](../overview.md#running-from-source).
Tests, fuzzing et tests entre machines : [docs/testing.md](../testing.md).

</details>

<details>
<summary><b>Questions</b></summary>

<br>

**Faut-il installer quelque chose sur le téléphone ou la tablette ?**
Non. Seul le PC exécute Vitral ; l’appareil ouvre une page en scannant le code QR.

**Quels ordinateurs peuvent partager leur écran ?**
Windows 10 et 11, et Linux avec GNOME, KDE Plasma, Sway, Hyprland ou Raspberry Pi OS. Un Mac sert
d’écran, dans son navigateur.

**Mon écran passe-t-il par un serveur ?**
Non. Il voyage chiffré, directement par votre réseau local ou un câble USB.

**Faut-il un faux adaptateur HDMI (dummy plug) ?**
Non. Sous Windows, le pilote d’affichage de Vitral ajoute les écrans ; sous Linux, c’est le
bureau qui les ajoute (GNOME, KDE Plasma 6, Sway ou Hyprland, dans une session Wayland).

**Et une petite tablette à côté d’un écran haute résolution ?**
L’écran de chaque appareil a sa propre échelle : 175 % sur une tablette et 150 % sur un
téléphone par défaut, de 100 à 250 % dans l’application, là où le bureau le permet.

**Est-ce gratuit ?**
Oui. Vitral est open source sous AGPL-3.0, et des licences commerciales existent pour les
produits fermés.

</details>

## Pour les développeurs et les agents d’IA

Vitral est un affichage distant à faible latence pour le navigateur, écrit en Rust : l’image
passe par WebTransport ou WebSocket jusqu’à un récepteur WebAssembly, ou jusqu’à votre
propre programme. Le texte arrive exact au pixel, lisible par les personnes comme par les
modèles de vision ; seules les zones modifiées sont envoyées, et la vidéo seulement là où ça
bouge. Les entrées (pointeur, clavier, tactile) reviennent et sont injectées dans le bureau,
et le protocole est ouvert ([`spec/`](../../spec)). Il convient aux agents de computer use
qui observent et pilotent un bureau, aux sandboxes, aux bureaux dans le cloud, aux bornes et
aux appareils OEM. Les crates, un exemple headless et la mise en place d’une sandbox sont
dans [docs/embedding.md](../embedding.md) (en anglais).

## Soutenir Vitral

Vitral est gratuit, sans publicité, sans compte ni pistage. S’il vous est utile, vous pouvez nous offrir un café.

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-fr.svg" alt="Offrez-nous un café" height="52"></a>
</p>

## Contribuer

Les contributions sont les bienvenues. Lisez d’abord
[CONTRIBUTING.md](../../CONTRIBUTING.md) (en anglais) : il décrit le flux de travail, les
règles de code et les règles de provenance. Contribuer suppose d’accepter le [Contributor
License Agreement](../../CLA.md) (en anglais), une seule fois, par un commentaire sur votre
première pull request. Les problèmes de sécurité passent par
[SECURITY.md](../../SECURITY.md), pas par des issues publiques.

## Licence

Le code est un logiciel libre sous [AGPL-3.0-only](../../LICENSES/AGPL-3.0-only.txt) ; la
spécification et la documentation sont sous [CC-BY-4.0](../../LICENSES/CC-BY-4.0.txt). «
Vitral » et son logo sont des marques de Mirrolabs ([TRADEMARKS.md](../../TRADEMARKS.md)).

## Licence commerciale

Vitral est gratuit sous AGPL-3.0. Les entreprises qui veulent utiliser son moteur, son
implémentation du protocole ou son récepteur pour navigateur dans des produits
propriétaires, des services SaaS ou cloud, des plateformes d’agents d’IA et de computer use,
ou des appareils OEM, sans les obligations de l’AGPL, peuvent obtenir une licence
commerciale. Détails dans [LICENSING.md](../../LICENSING.md#commercial-licensing) (en
anglais) ; contact : [hola@mirrolabs.com](mailto:hola@mirrolabs.com).
