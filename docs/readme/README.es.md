<!-- SPDX-License-Identifier: CC-BY-4.0 -->
<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../assets/readme/banner-es-dark.svg">
    <img src="../assets/readme/banner-es-light.svg" alt="Vitral — Cualquier teléfono, tablet o navegador se vuelve otra pantalla para tu PC" width="100%">
  </picture>
</h1>

<p align="center"><sub>
  <a href="../../README.md">English</a> · <b>Español</b> · <a href="README.pt.md">Português (Brasil)</a> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <a href="README.it.md">Italiano</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.ru.md">Русский</a><br>
  <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.hi.md">हिन्दी</a>
</sub></p>

<p align="center">
  Libre y de código abierto. Nada que instalar en el dispositivo.<br>
  <sub>Esta es una traducción del <a href="../../README.md">README en inglés</a>; si difieren, vale el inglés.</sub>
</p>

<p align="center">
  <a href="../../LICENSING.md"><img src="../assets/readme/badge-license.svg" alt="Licencia: AGPL-3.0" height="28"></a>
  <a href="#descargar"><img src="../assets/readme/badge-platforms.svg" alt="PC: Windows y Linux" height="28"></a>
  <a href="#cómo-funciona"><img src="../assets/readme/badge-receiver.svg" alt="Pantalla: cualquier navegador" height="28"></a>
  <a href="https://vitral.sh/"><img src="../assets/readme/badge-languages.svg" alt="18 idiomas" height="28"></a>
</p>

<p align="center">
  <a href="https://vitral.sh/">Sitio web</a> ·
  <a href="#descargar">Descargar</a> ·
  <a href="../overview.md">Documentación</a> ·
  <a href="#apoya-a-vitral">Apoyar</a>
</p>

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-es.svg" alt="Invítanos un café" height="36"></a>
</p>

<p align="center">
  <img src="../assets/readme/window-moves.gif" alt="Un escritorio Linux y un teléfono lado a lado: una ventana de terminal sale del monitor y llega al teléfono con el texto nítido" width="880">
  <br><sub>Grabación real: una ventana pasa de un escritorio Linux a un teléfono que abrió una página.</sub>
</p>

## Qué es

Vitral es software libre y de código abierto que convierte un teléfono, una tablet, un iPad,
un portátil viejo o cualquier navegador en un segundo monitor para un PC con Windows o
Linux, por Wi-Fi o con un cable USB-C. El dispositivo no instala nada: escanea un código QR
y abre una página. Cada dispositivo puede extender el escritorio o duplicarlo, varios a la
vez, con táctil, teclado y sonido. El texto llega píxel por píxel, solo
lo que se mueve viaja como video, y el enlace va cifrado de extremo a extremo, sin cuentas
ni nube.

## Descargar

| Computador | Paquete |
|---|---|
| **Windows** 10 y 11, x86-64 | `.zip`: descomprímelo y abre `vitral.exe` |
| **Linux** con GNOME, KDE Plasma, Sway o Hyprland, x86-64 | `.tar.gz`: descomprímelo y ejecuta `vitral` |
| **Raspberry Pi** 4 y 5 | [Guía (en inglés)](../raspberry-pi.md) |

Están en **[vitral.sh](https://vitral.sh/#download)** y en la
[página de versiones](https://github.com/mirrolabs/vitral/releases). Un Mac sirve como
pantalla, en su navegador.

## Úsalo en tres pasos

1. **Abre Vitral** en tu PC.
2. **Escanea el código QR** que muestra con el teléfono o la tablet. La página se abre en su navegador.
3. **Listo.** Ya es otra pantalla: arrastra ventanas hacia ella, tócala y escribe desde ella.

## Funciones

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/features-es-still.svg">
    <img src="../assets/readme/features-es.svg" alt="Las 12 funciones de Vitral, una tras otra: Varias pantallas a la vez; Texto exacto; Video solo donde algo se mueve; Extender o clonar; Táctil y teclado; Sonido; Wi-Fi o USB-C; Cifrado poscuántico; Sin cuentas ni nube; 18 idiomas; Windows y Linux; Cualquier navegador" width="640">
  </picture>
</p>

<details>
<summary>Las 12 funciones</summary>

- **Varias pantallas a la vez**: Teléfono, tablet y portátil, cada uno un monitor propio.
- **Texto exacto**: Sin pérdidas, píxel por píxel.
- **Video solo donde algo se mueve**: En la GPU; lo demás, exacto.
- **Extender o clonar**: Una pantalla propia o una copia.
- **Táctil y teclado**: Toca, desplázate y escribe.
- **Sonido**: El audio de tu PC, en el equipo.
- **Wi-Fi o USB-C**: O un cable, más estable.
- **Cifrado poscuántico**: Noise, ML-KEM-768 + X25519. Emparejado; nunca sin cifrar.
- **Sin cuentas ni nube**: Directo de tu PC al dispositivo.
- **18 idiomas**: La app y la web hablan el tuyo.
- **Windows y Linux**: Windows 10 y 11, y los principales escritorios Linux.
- **Cualquier navegador**: Android, iOS, portátiles y TV.

</details>

## Cómo funciona

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/how-es-still.svg">
    <img src="../assets/readme/how-es.svg" alt="Cómo funciona: el PC captura su pantalla y mira qué cambió. Nada: no se envía nada. Texto y zonas quietas: mosaicos exactos, sin pérdidas. Zonas en movimiento: mosaicos de video, con el códec del sistema. Ambos van por un enlace cifrado (WebTransport o WebSocket), por Wi-Fi o USB-C, a un receptor en el navegador (WebAssembly), que los dibuja en un canvas en el dispositivo." width="440">
  </picture>
</p>

El PC graba su pantalla y la divide en mosaicos de 32 por 32 píxeles. Los que cambian
una y otra vez viajan como video, con los códecs del propio sistema; todo lo demás se envía
exacto y se guarda en el dispositivo, así que una ventana que se mueve se copia allí en lugar
de enviarse de nuevo. El enlace va cifrado de extremo a extremo, y el receptor es Rust
compilado a WebAssembly que dibuja en un canvas.

El enlace usa Noise con un intercambio de claves híbrido poscuántico (ML-KEM-768 + X25519),
cuyas claves dependen de ambos. Así el intercambio de claves queda protegido frente a los
ataques de «guardar ahora, descifrar después»: el tráfico grabado hoy no podrá descifrarlo más
adelante un computador cuántico que rompa solo X25519. Más en [SECURITY.md](../../SECURITY.md#how-vitral-protects-you).

El protocolo es abierto y está documentado en [`spec/`](../../spec/protocol-v0.md): cualquiera puede escribir
su propio emisor o receptor.

<p align="center">
  <img src="../assets/readme/tiles.svg" alt="Una ventana se mueve sobre una cuadrícula de mosaicos de 32 por 32 píxeles: los mosaicos por los que pasa se encienden como video y, cuando se detiene, vuelven a ser exactos" width="880">
</p>

Vitral también es un motor que se puede integrar:
[`vitral-engine`](../../crates/vitral-engine), [`vitral-proto`](../../crates/vitral-proto) y
[`vitral-web`](../../crates/vitral-web), con el protocolo abierto documentado en
[`spec/`](../../spec).

Más (en inglés): [visión general](../overview.md) ·
[arquitectura](../architecture.md) ·
[video](../video.md) ·
[audio](../audio.md) ·
[USB](../usb.md) ·
[seguridad](../security.md) ·
[protocolo](../../spec/protocol-v0.md)

<details>
<summary><b>Compilar desde el código fuente</b></summary>

<br>

Necesitas una versión estable reciente de Rust. En Linux, además, `libxkbcommon-dev`,
`libpipewire-0.3-dev`, `clang`, `libgstreamer1.0-dev`,
`libgstreamer-plugins-base1.0-dev`, `libasound2-dev`, `libgbm-dev`,
`libwayland-dev` y `libxcb1-dev`.

```sh
git clone https://github.com/mirrolabs/vitral
cd vitral
scripts/build-web.sh                # the browser receiver: wasm32 target and wasm-bindgen-cli
cargo run --release --bin vitral    # the application
cargo test --workspace              # the tests
```

Cada parte por separado, desde la terminal: [docs/overview.md](../overview.md#running-from-source).
Pruebas, fuzzing y pruebas entre equipos: [docs/testing.md](../testing.md).

</details>

<details>
<summary><b>Preguntas</b></summary>

<br>

**¿Tengo que instalar algo en el teléfono o la tablet?**
No. Solo el PC ejecuta Vitral; el dispositivo abre una página al escanear el código QR.

**¿Qué computadores pueden compartir su pantalla?**
Windows 10 y 11, y Linux con GNOME, KDE Plasma, Sway, Hyprland o Raspberry Pi OS. Un Mac sirve como
pantalla, en su navegador.

**¿Mi pantalla pasa por un servidor?**
No. Viaja cifrada, directamente por tu red local o por un cable USB.

**¿Hace falta un adaptador HDMI falso (dummy plug)?**
No. En Windows, el propio driver de pantalla de Vitral añade las pantallas; en Linux, las
añade el escritorio (GNOME, KDE Plasma 6, Sway o Hyprland, en una sesión Wayland).

**¿Y una tablet pequeña junto a un monitor de alta resolución?**
La pantalla de cada dispositivo tiene su propia escala: 175 % en una tablet y 150 % en un
teléfono por defecto, de 100 a 250 % en la aplicación, donde el escritorio lo permite.

**¿Es gratis?**
Sí. Vitral es código abierto bajo la AGPL-3.0, y hay licencias comerciales para productos
cerrados.

</details>

## Para desarrolladores y agentes de IA

Vitral es una pantalla remota de baja latencia para el navegador, escrita en Rust: la imagen
viaja por WebTransport o WebSocket hasta un receptor en WebAssembly, o hasta un programa
propio. El texto llega exacto al píxel, legible para personas y para modelos de visión; solo
se envían las regiones que cambian, y video solo donde algo se mueve. La entrada (puntero,
teclado, táctil) vuelve y se inyecta en el escritorio, y el protocolo es abierto
([`spec/`](../../spec)). Sirve para agentes de computer use que ven y manejan un escritorio,
sandboxes, escritorios en la nube, kioscos y dispositivos OEM. Los crates, un ejemplo
headless y cómo montar un sandbox están en [docs/embedding.md](../embedding.md) (en inglés).

## Apoya a Vitral

Vitral es gratis, sin anuncios, cuentas ni rastreo. Si te sirve, puedes invitarnos un café.

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-es.svg" alt="Invítanos un café" height="52"></a>
</p>

## Contribuir

Las contribuciones son bienvenidas. Lee primero [CONTRIBUTING.md](../../CONTRIBUTING.md) (en
inglés): explica el flujo de trabajo, las normas de código y las reglas de procedencia. Para
contribuir hay que aceptar el [Acuerdo de Licencia de Contribuidor](../../CLA.md) (en
inglés), una sola vez, con un comentario en tu primer pull request. Los problemas de
seguridad van por [SECURITY.md](../../SECURITY.md), no por issues públicos.

## Licencia

El código es software libre bajo la [AGPL-3.0-only](../../LICENSES/AGPL-3.0-only.txt); la
especificación y la documentación, bajo [CC-BY-4.0](../../LICENSES/CC-BY-4.0.txt). «Vitral»
y su logotipo son marcas de Mirrolabs ([TRADEMARKS.md](../../TRADEMARKS.md)).

## Licencia comercial

Vitral es gratis bajo la AGPL-3.0. Las empresas que quieran usar su motor, su implementación
del protocolo o su receptor web en productos propietarios, servicios SaaS o en la nube,
plataformas de agentes de IA y de computer use, o dispositivos OEM, sin las obligaciones de
la AGPL, pueden obtener una licencia comercial. Los detalles están en
[LICENSING.md](../../LICENSING.md#commercial-licensing) (en inglés); contacto:
[hola@mirrolabs.com](mailto:hola@mirrolabs.com).
