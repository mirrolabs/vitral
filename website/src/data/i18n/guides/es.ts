// SPDX-License-Identifier: CC-BY-4.0
import type { GuidesCopy } from '../../guides';

const es: GuidesCopy = {
  kicker: 'Guías',
  title: 'Guías paso a paso.',
  steps: 'Pasos',
  faq: 'Preguntas',
  more: 'Más guías',
  download: 'Descargar Vitral',
  home: 'Vitral',
  windows: {
    nav: 'Segundo monitor en Windows',
    title: 'Tablet como segundo monitor en Windows 10 y 11 — Vitral',
    description:
      'Usa una tablet, un celular o un iPad como segundo monitor en Windows 10 y 11, por Wi-Fi o USB-C: instala Vitral, escanea un QR y extiende el escritorio.',
    h1: 'Usa una tablet o un celular como segundo monitor en Windows',
    lead: 'Vitral agrega una tablet, un celular, un iPad o un portátil a un PC con Windows 10 u 11 como un monitor más, por Wi-Fi o por cable USB-C. El dispositivo solo necesita su navegador: no se instala nada en él.',
    steps: [
      { title: 'Instala Vitral en el PC', text: 'Ejecuta el instalador de un solo comando en PowerShell, o descarga el .zip, descomprímelo y abre vitral.exe. El instalador no necesita permisos de administrador. Extender la pantalla y abrir el firewall piden permisos de administrador una vez.' },
      { title: 'Permítelo si Windows avisa', text: 'Esta beta aún no está firmada. Si Windows muestra «Windows protegió su PC», haz clic en «Más información» y luego en «Ejecutar de todas formas».' },
      { title: 'Conecta el dispositivo', text: 'Pon la tablet o el celular en la misma red Wi-Fi que el PC, o conéctalo con un cable USB-C.' },
      { title: 'Escanea el código QR', text: 'En Vitral, elige extender el escritorio o duplicarlo y escanea el código QR con el dispositivo. La pantalla se abre en su navegador.' },
      { title: 'Úsalo como monitor', text: 'Windows ve un monitor más: arrastra ventanas a él, y toca y escribe desde el dispositivo. Agrega más dispositivos igual.' },
    ],
    faq: [
      { q: '¿Funciona en Windows 10?', a: 'Sí. Vitral funciona en Windows 10 y Windows 11 en PC x86-64, y una tablet o un celular sirve como segundo monitor en ambos.' },
      { q: '¿Cuántos monitores puedo agregar en Windows?', a: 'Con Vitral, varios dispositivos pueden ser monitores de un mismo PC con Windows a la vez, cada uno una pantalla propia. Cuántos van fluidos depende del computador y del Wi-Fi.' },
      { q: '¿Por qué Windows avisa al abrir Vitral?', a: 'Esta beta de Vitral aún no está firmada, así que Windows no reconoce al editor. El código es abierto y cada descarga se puede comprobar con su SHA-256 publicado.' },
    ],
  },
  linux: {
    nav: 'Segunda pantalla en Linux',
    title: 'Monitor extra para Linux: GNOME, KDE Plasma, Sway, Hyprland',
    description:
      'Usa una tablet, un celular o un portátil como segunda pantalla de Linux en GNOME, KDE Plasma, Sway o Hyprland, por Wi-Fi o USB-C. Gratis, código abierto.',
    h1: 'Una tablet o un celular como segundo monitor en Linux',
    lead: 'Vitral agrega una tablet, un celular o un portátil como un monitor más de un escritorio Linux con GNOME, KDE Plasma, Sway, Hyprland o Raspberry Pi OS. Funciona en espacio de usuario: sin módulo del kernel y sin root.',
    steps: [
      { title: 'Instala Vitral', text: 'Ejecuta el instalador de un solo comando en una terminal, o descarga el .tar.gz, descomprímelo y ejecuta vitral. Se instala solo para tu usuario.' },
      { title: 'Revisa tu escritorio', text: 'Funcionan GNOME, KDE Plasma, Sway y Hyprland en PC x86-64, y Raspberry Pi OS en una Raspberry Pi 4 o 5.' },
      { title: 'Conecta el dispositivo', text: 'Pon la tablet o el celular en la misma red Wi-Fi que el computador, o conéctalo con un cable USB-C.' },
      { title: 'Escanea el código QR', text: 'Abre Vitral, elige extender el escritorio o duplicarlo y escanea el código QR con el dispositivo. La pantalla se abre en su navegador.' },
      { title: 'Lleva ventanas a él', text: 'El dispositivo es un monitor más del escritorio: mueve ventanas a él como a cualquier monitor, y toca y escribe en él.' },
    ],
    faq: [
      { q: '¿Vitral funciona en Wayland?', a: 'Sí. Vitral funciona en GNOME, KDE Plasma, Sway y Hyprland con Wayland: en GNOME graba la pantalla con PipeWire, y en Sway y Hyprland con screencopy.' },
      { q: '¿Necesito root o un módulo del kernel?', a: 'No. Vitral funciona solo en espacio de usuario, sin módulo del kernel ni root, y su instalador lo pone en las carpetas de tu propio usuario.' },
      { q: '¿Una Raspberry Pi puede ser el computador o la pantalla?', a: 'Las dos cosas. Una Raspberry Pi 4 o 5 con Raspberry Pi OS puede compartir su escritorio con Vitral, y una Raspberry Pi con Chromium puede ser pantalla de otro computador.' },
    ],
  },
  wireless: {
    nav: 'Pantalla inalámbrica',
    title: 'Segunda pantalla inalámbrica por Wi-Fi o USB-C — Vitral',
    description:
      'Extiende o duplica la pantalla de tu PC en una tablet o un celular por Wi-Fi, sin cables, o por USB-C para una conexión más estable. Cifrado y gratis.',
    h1: 'Una segunda pantalla inalámbrica por Wi-Fi',
    lead: 'Vitral extiende o duplica la pantalla de un PC con Windows o Linux en una tablet, un celular o un portátil por la red Wi-Fi local, sin cables y sin instalar nada en el dispositivo. Un cable USB-C es una opción para una conexión más estable.',
    steps: [
      { title: 'Instala Vitral en el PC', text: 'En Windows 10 u 11, o en Linux con GNOME, KDE Plasma, Sway o Hyprland, con el instalador de un solo comando o la descarga.' },
      { title: 'Usa la misma Wi-Fi', text: 'Conecta el PC y el dispositivo a la misma red local. La pantalla viaja directo entre ellos, cifrada, nunca por un servidor.' },
      { title: 'Escanea el código QR', text: 'Escanea con el dispositivo el código QR que muestra Vitral. Su navegador abre la pantalla, extendida o duplicada.' },
      { title: 'Escucha y toca', text: 'El sonido del PC suena en el dispositivo, y puedes tocar, desplazarte y escribir en él.' },
      { title: 'O usa un cable USB-C', text: 'Para una conexión más estable, conecta el dispositivo con un cable USB-C y activa en él el anclaje USB: Vitral usa entonces el cable, sin Wi-Fi.' },
    ],
    faq: [
      { q: '¿La conexión inalámbrica es segura?', a: 'Sí. Vitral cifra la conexión de extremo a extremo con ML-KEM-768 y X25519, los dispositivos se emparejan antes de conectarse y no existe un modo sin cifrar.' },
      { q: '¿Por qué usar un cable USB-C en vez de Wi-Fi?', a: 'Un cable USB-C es más rápido y estable que el Wi-Fi: ningún otro dispositivo lo comparte y nada se pierde en él. Vitral reconoce el cable solo y no necesita un controlador para él.' },
      { q: '¿Puedo duplicar la pantalla en vez de extenderla?', a: 'Sí. Con Vitral cada dispositivo puede recibir una pantalla propia, que extiende el escritorio, o una copia de una pantalla que el PC ya tiene.' },
    ],
  },
};

export default es;
