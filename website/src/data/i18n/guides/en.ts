// SPDX-License-Identifier: CC-BY-4.0
// The guide pages' copy; English is the reference text.
import type { GuidesCopy } from '../../guides';

const en: GuidesCopy = {
  kicker: 'Guides',
  title: 'Step-by-step guides.',
  steps: 'Steps',
  faq: 'Questions',
  more: 'More guides',
  download: 'Download Vitral',
  home: 'Vitral',
  windows: {
    nav: 'Second monitor on Windows',
    title: 'Tablet as a second monitor on Windows 10 and 11 — Vitral',
    description:
      'How to use a tablet, phone or iPad as a second monitor on Windows 10 and 11, over Wi-Fi or USB-C: install Vitral, scan a QR code, extend the desktop.',
    h1: 'Use a tablet or phone as a second monitor on Windows',
    lead: 'Vitral adds a tablet, phone, iPad or laptop to a Windows 10 or 11 PC as one more monitor, over Wi-Fi or a USB-C cable. The device needs only its browser: nothing is installed on it.',
    steps: [
      { title: 'Install Vitral on the PC', text: 'Run the one-command installer in PowerShell, or download the .zip, unzip it and open vitral.exe. The installer needs no administrator rights. Extending the screen and opening the firewall ask for administrator rights once.' },
      { title: 'Allow it if Windows warns', text: 'This beta is not signed yet. If Windows shows “Windows protected your PC”, click “More info”, then “Run anyway”.' },
      { title: 'Connect the device', text: 'Put the tablet or phone on the same Wi-Fi network as the PC, or connect it with a USB-C cable.' },
      { title: 'Scan the QR code', text: 'In Vitral, choose to extend the desktop or mirror it, then scan the QR code with the device. The screen opens in its browser.' },
      { title: 'Use it as a monitor', text: 'Windows sees one more monitor: drag windows onto it, and tap and type on the device. Add more devices the same way.' },
    ],
    faq: [
      { q: 'Does it work on Windows 10?', a: 'Yes. Vitral runs on Windows 10 and Windows 11 on x86-64 PCs, and a tablet or phone works as a second monitor on both.' },
      { q: 'How many monitors can I add on Windows?', a: 'Several devices can be monitors of one Windows PC at the same time with Vitral, each its own screen. How many stay smooth depends on the computer and the Wi-Fi.' },
      { q: 'Why does Windows warn when I open Vitral?', a: 'This beta of Vitral is not signed yet, so Windows does not recognise the publisher. The code is open and every download can be checked against its published SHA-256.' },
    ],
  },
  linux: {
    nav: 'Second monitor on Linux',
    title: 'Second monitor for Linux: GNOME, KDE Plasma, Sway, Hyprland',
    description:
      'How to use a tablet, phone or laptop as a second screen for Linux on GNOME, KDE Plasma, Sway or Hyprland, over Wi-Fi or USB-C. Free, open source.',
    h1: 'A tablet or phone as a second monitor on Linux',
    lead: 'Vitral adds a tablet, phone or laptop as one more monitor of a Linux desktop on GNOME, KDE Plasma, Sway, Hyprland or Raspberry Pi OS. It runs in user space: no kernel module and no root.',
    steps: [
      { title: 'Install Vitral', text: 'Run the one-command installer in a terminal, or download the .tar.gz, unpack it and run vitral. It installs for your user only.' },
      { title: 'Check your desktop', text: 'GNOME, KDE Plasma, Sway and Hyprland on x86-64 PCs work, and Raspberry Pi OS on a Raspberry Pi 4 or 5.' },
      { title: 'Connect the device', text: 'Put the tablet or phone on the same Wi-Fi network as the computer, or connect it with a USB-C cable.' },
      { title: 'Scan the QR code', text: 'Open Vitral, choose to extend the desktop or mirror it, and scan the QR code with the device. The screen opens in its browser.' },
      { title: 'Move windows onto it', text: 'The device is one more monitor of the desktop: move windows onto it as onto any monitor, and tap and type on it.' },
    ],
    faq: [
      { q: 'Does Vitral work on Wayland?', a: 'Yes. Vitral works on GNOME, KDE Plasma, Sway and Hyprland under Wayland: on GNOME it records the screen through PipeWire, on Sway and Hyprland through screencopy.' },
      { q: 'Do I need root or a kernel module?', a: 'No. Vitral runs in user space only, with no kernel module and no root, and its installer puts it in your user’s own folders.' },
      { q: 'Can a Raspberry Pi be the computer or the screen?', a: 'Both. A Raspberry Pi 4 or 5 with Raspberry Pi OS can share its desktop with Vitral, and a Raspberry Pi with Chromium can be a screen of another computer.' },
    ],
  },
  wireless: {
    nav: 'Wireless second screen',
    title: 'Wireless second screen over Wi-Fi or USB-C — Vitral',
    description:
      'Extend or mirror your PC’s screen to a tablet or phone over Wi-Fi, with no cables, or over USB-C for a steadier link. Encrypted, free, nothing to install.',
    h1: 'A wireless second screen over Wi-Fi',
    lead: 'Vitral extends or mirrors the screen of a Windows or Linux PC to a tablet, phone or laptop over the local Wi-Fi network, with no cables and nothing to install on the device. A USB-C cable is an option for a steadier link.',
    steps: [
      { title: 'Install Vitral on the PC', text: 'On Windows 10 or 11, or on Linux with GNOME, KDE Plasma, Sway or Hyprland, with the one-command installer or the download.' },
      { title: 'Join the same Wi-Fi', text: 'Connect the PC and the device to the same local network. The screen travels straight between them, encrypted, never through a server.' },
      { title: 'Scan the QR code', text: 'Scan the QR code Vitral shows with the device. Its browser opens the screen, extended or mirrored.' },
      { title: 'Listen and touch', text: 'The PC’s sound plays on the device, and you can tap, scroll and type on it.' },
      { title: 'Or use a USB-C cable', text: 'For a steadier link, connect the device with a USB-C cable and turn on USB tethering on it: Vitral then uses the cable, with no Wi-Fi.' },
    ],
    faq: [
      { q: 'Is the wireless connection secure?', a: 'Yes. Vitral encrypts the link end to end with ML-KEM-768 and X25519, devices pair before they connect, and there is no unencrypted mode.' },
      { q: 'Why use a USB-C cable instead of Wi-Fi?', a: 'A USB-C cable is faster and steadier than Wi-Fi: no other device shares it and nothing is lost on it. Vitral recognises the cable by itself and needs no driver for it.' },
      { q: 'Can I mirror my screen instead of extending it?', a: 'Yes. With Vitral each device can get a screen of its own, which extends the desktop, or a copy of a screen the PC already has.' },
    ],
  },
};

export default en;
