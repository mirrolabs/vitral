<!-- SPDX-License-Identifier: CC-BY-4.0 -->
<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../assets/readme/banner-pt-dark.svg">
    <img src="../assets/readme/banner-pt-light.svg" alt="Vitral — Qualquer celular, tablet ou navegador vira outra tela para o seu PC" width="100%">
  </picture>
</h1>

<p align="center"><sub>
  <a href="../../README.md">English</a> · <a href="README.es.md">Español</a> · <b>Português (Brasil)</b> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <a href="README.it.md">Italiano</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.ru.md">Русский</a><br>
  <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.hi.md">हिन्दी</a>
</sub></p>

<p align="center">
  Livre e de código aberto. Nada para instalar no dispositivo.<br>
  <sub>Esta é uma tradução do <a href="../../README.md">README em inglês</a>; se houver diferença, vale o inglês.</sub>
</p>

<p align="center">
  <a href="../../LICENSING.md"><img src="../assets/readme/badge-license.svg" alt="Licença: AGPL-3.0" height="28"></a>
  <a href="#baixar"><img src="../assets/readme/badge-platforms.svg" alt="PC: Windows e Linux" height="28"></a>
  <a href="#como-funciona"><img src="../assets/readme/badge-receiver.svg" alt="Tela: qualquer navegador" height="28"></a>
  <a href="https://vitral.sh/pt/"><img src="../assets/readme/badge-languages.svg" alt="18 idiomas" height="28"></a>
</p>

<p align="center">
  <a href="https://vitral.sh/pt/">Site</a> ·
  <a href="#baixar">Baixar</a> ·
  <a href="../overview.md">Documentação</a> ·
  <a href="#apoie-o-vitral">Apoiar</a>
</p>

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-pt.svg" alt="Pague um café pra gente" height="36"></a>
</p>

<p align="center">
  <img src="../assets/readme/window-moves.gif" alt="Um desktop Linux e um celular lado a lado: uma janela de terminal sai do monitor e chega ao celular com o texto nítido" width="880">
  <br><sub>Gravação real: uma janela passa de um desktop Linux para um celular que abriu uma página.</sub>
</p>

## O que é

O Vitral é um software livre e de código aberto que transforma um celular, tablet, iPad,
notebook antigo ou qualquer navegador em um segundo monitor para um PC com Windows ou Linux,
por Wi-Fi ou cabo USB-C. O dispositivo não instala nada: ele lê um código QR e abre uma
página. Cada dispositivo pode estender a área de trabalho ou espelhá-la, vários ao mesmo
tempo, com toque, teclado e som. O texto chega pixel por pixel, só o que
se move viaja como vídeo, e a conexão é criptografada de ponta a ponta, sem contas e sem
nuvem.

## Baixar

| Computador | Pacote |
|---|---|
| **Windows** 10 e 11, x86-64 | `.zip`: descompacte e abra o `vitral.exe` |
| **Linux** com GNOME, KDE Plasma, Sway ou Hyprland, x86-64 | `.tar.gz`: descompacte e execute o `vitral` |
| **Raspberry Pi** 4 e 5 | [Guia (em inglês)](../raspberry-pi.md) |

Baixe em **[vitral.sh](https://vitral.sh/pt/#download)** ou na
[página de versões](https://github.com/mirrolabs/vitral/releases). Um Mac funciona como
tela, no navegador.

## Use em três passos

1. **Abra o Vitral** no seu PC.
2. **Escaneie o código QR** que ele mostra com o celular ou o tablet. A página abre no navegador.
3. **Pronto.** Já é mais uma tela: arraste janelas para ela, toque e digite nela.

## Recursos

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/features-pt-still.svg">
    <img src="../assets/readme/features-pt.svg" alt="Os 12 recursos do Vitral, um após o outro: Várias telas ao mesmo tempo; Texto exato; Vídeo só onde algo se move; Estender ou espelhar; Toque e teclado; Som; Wi-Fi ou USB-C; Criptografia pós-quântica; Sem contas, sem nuvem; 18 idiomas; Windows e Linux; Qualquer navegador" width="640">
  </picture>
</p>

<details>
<summary>Os 12 recursos</summary>

- **Várias telas ao mesmo tempo**: Celular, tablet e notebook, cada um um monitor próprio.
- **Texto exato**: Sem perdas, pixel por pixel.
- **Vídeo só onde algo se move**: Na GPU; o resto continua exato.
- **Estender ou espelhar**: Uma tela própria ou uma cópia.
- **Toque e teclado**: Toque, role e digite.
- **Som**: O áudio do PC no dispositivo.
- **Wi-Fi ou USB-C**: Ou um cabo, mais estável.
- **Criptografia pós-quântica**: Noise, ML-KEM-768 + X25519. Pareado; sempre criptografado.
- **Sem contas, sem nuvem**: Direto do PC para o dispositivo.
- **18 idiomas**: O app e a página falam o seu.
- **Windows e Linux**: Windows 10 e 11, e os principais desktops Linux.
- **Qualquer navegador**: Android, iOS, notebooks e TVs.

</details>

## Como funciona

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/how-pt-still.svg">
    <img src="../assets/readme/how-pt.svg" alt="Captura de tela (no PC) → O que mudou? nada: Nada é enviado; texto, áreas paradas: Blocos exatos (sem perdas); áreas em movimento: Blocos de vídeo (codec do sistema) → Conexão criptografada (WebTransport · WebSocket) → Wi-Fi ou USB-C → Receptor no navegador (WebAssembly) → Canvas (no dispositivo)" width="440">
  </picture>
</p>

O PC grava a tela e a divide em blocos de 32 por 32 pixels. Os blocos que não param de
mudar viajam como vídeo, pelos codecs do próprio sistema; todo o resto é enviado exato e fica
guardado no dispositivo, então uma janela que se move é copiada lá em vez de ser enviada de
novo. A conexão é criptografada de ponta a ponta, e o receptor é Rust compilado para
WebAssembly, desenhando num canvas.

A conexão usa Noise com uma troca de chaves híbrida pós-quântica (ML-KEM-768 + X25519),
cujas chaves dependem das duas. Isso protege a troca de chaves contra ataques do tipo “armazenar
agora, descriptografar depois”: o tráfego gravado hoje não poderá ser descriptografado mais
tarde por um computador quântico que quebre só o X25519. Detalhes em [SECURITY.md](../../SECURITY.md#how-vitral-protects-you).

O protocolo é aberto e está documentado em [`spec/`](../../spec/protocol-v0.md): qualquer pessoa pode escrever
o seu próprio emissor ou receptor.

<p align="center">
  <img src="../assets/readme/tiles.svg" alt="Uma janela se move sobre uma grade de blocos de 32 por 32 pixels: os blocos por onde ela passa acendem como vídeo e, quando ela para, voltam a ser exatos" width="880">
</p>

O Vitral também é um motor que pode ser incorporado:
[`vitral-engine`](../../crates/vitral-engine), [`vitral-proto`](../../crates/vitral-proto) e
[`vitral-web`](../../crates/vitral-web), com o protocolo aberto documentado em
[`spec/`](../../spec).

Mais (em inglês): [visão geral](../overview.md) ·
[arquitetura](../architecture.md) ·
[vídeo](../video.md) ·
[áudio](../audio.md) ·
[USB](../usb.md) ·
[segurança](../security.md) ·
[protocolo](../../spec/protocol-v0.md)

<details>
<summary><b>Compilar a partir do código-fonte</b></summary>

<br>

Você precisa de uma versão estável recente do Rust. No Linux, também de `libxkbcommon-dev`,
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

Cada parte separadamente, pelo terminal: [docs/overview.md](../overview.md#running-from-source).
Testes, fuzzing e testes entre máquinas: [docs/testing.md](../testing.md).

</details>

<details>
<summary><b>Perguntas</b></summary>

<br>

**Preciso instalar alguma coisa no celular ou no tablet?**
Não. Só o PC roda o Vitral; o dispositivo abre uma página ao escanear o código QR.

**Quais computadores podem compartilhar a tela?**
Windows 10 e 11, e Linux com GNOME, KDE Plasma, Sway, Hyprland ou Raspberry Pi OS. Um Mac funciona como
tela, no navegador.

**Minha tela passa por um servidor?**
Não. Ela viaja criptografada, direto pela sua rede local ou por um cabo USB.

**Preciso de um adaptador HDMI falso (dummy plug)?**
Não. No Windows, o próprio driver de vídeo do Vitral adiciona as telas; no Linux, quem as
adiciona é o ambiente de trabalho (GNOME, KDE Plasma 6, Sway ou Hyprland, numa sessão Wayland).

**E um tablet pequeno ao lado de um monitor de alta resolução?**
A tela de cada dispositivo tem a sua própria escala: 175 % num tablet e 150 % num celular
por padrão, de 100 a 250 % no aplicativo, onde o ambiente de trabalho permite.

**É grátis?**
Sim. O Vitral é código aberto sob a AGPL-3.0, e há licenças comerciais para produtos
fechados.

</details>

## Para desenvolvedores e agentes de IA

O Vitral é um display remoto de baixa latência para o navegador, escrito em Rust: a imagem
vai por WebTransport ou WebSocket até um receptor em WebAssembly, ou até um programa seu. O
texto chega exato no pixel, legível por pessoas e por modelos de visão; só as regiões que
mudam são enviadas, e vídeo só onde algo se move. A entrada (ponteiro, teclado, toque) volta
e é injetada na área de trabalho, e o protocolo é aberto ([`spec/`](../../spec)). Serve para
agentes de computer use que veem e controlam uma área de trabalho, sandboxes, desktops na
nuvem, quiosques e dispositivos OEM. Os crates, um exemplo headless e a montagem de um
sandbox estão em [docs/embedding.md](../embedding.md) (em inglês).

## Apoie o Vitral

O Vitral é gratuito, sem anúncios, contas ou rastreamento. Se ele te ajuda, você pode nos pagar um café.

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-pt.svg" alt="Pague um café pra gente" height="52"></a>
</p>

## Contribuir

Contribuições são bem-vindas. Leia antes o [CONTRIBUTING.md](../../CONTRIBUTING.md) (em
inglês): ele explica o fluxo de trabalho, os padrões de código e as regras de procedência.
Para contribuir é preciso aceitar o [Contrato de Licença de Contribuidor](../../CLA.md) (em
inglês), uma única vez, com um comentário no seu primeiro pull request. Problemas de
segurança vão pelo [SECURITY.md](../../SECURITY.md), não por issues públicas.

## Licença

O código é software livre sob a [AGPL-3.0-only](../../LICENSES/AGPL-3.0-only.txt); a
especificação e a documentação estão sob [CC-BY-4.0](../../LICENSES/CC-BY-4.0.txt). "Vitral"
e seu logotipo são marcas da Mirrolabs ([TRADEMARKS.md](../../TRADEMARKS.md)).

## Licença comercial

O Vitral é gratuito sob a AGPL-3.0. Empresas que queiram usar seu motor, sua implementação
do protocolo ou seu receptor para navegador em produtos proprietários, serviços SaaS ou em
nuvem, plataformas de agentes de IA e de computer use, ou dispositivos OEM, sem as
obrigações da AGPL, podem obter uma licença comercial. Os detalhes estão no
[LICENSING.md](../../LICENSING.md#commercial-licensing) (em inglês); contato:
[hola@mirrolabs.com](mailto:hola@mirrolabs.com).
