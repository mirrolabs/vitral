// SPDX-License-Identifier: CC-BY-4.0
import type { GuidesCopy } from '../../guides';

const nl: GuidesCopy = {
  kicker: 'Handleidingen',
  title: 'Stap-voor-stap-handleidingen.',
  steps: 'Stappen',
  faq: 'Vragen',
  more: 'Meer handleidingen',
  download: 'Vitral downloaden',
  home: 'Vitral',
  windows: {
    nav: 'Tweede scherm op Windows',
    title: 'Tablet als tweede scherm op Windows 10 en 11 — Vitral',
    description:
      'Een tablet, telefoon of iPad als tweede scherm op Windows 10 en 11, via wifi of USB-C: installeer Vitral, scan de QR-code, breid je bureaublad uit.',
    h1: 'Gebruik een tablet of telefoon als tweede scherm op Windows',
    lead: 'Vitral voegt een tablet, telefoon, iPad of laptop toe aan een pc met Windows 10 of 11 als extra monitor, via wifi of een USB-C-kabel. Het toestel heeft alleen zijn browser nodig: er wordt niets op geïnstalleerd.',
    steps: [
      { title: 'Installeer Vitral op de pc', text: 'Voer de installatie met één opdracht uit in PowerShell, of download de .zip, pak hem uit en open vitral.exe. De installatie heeft geen beheerdersrechten nodig. Het scherm uitbreiden en de firewall openen vragen eenmalig om beheerdersrechten.' },
      { title: 'Sta het toe als Windows waarschuwt', text: 'Deze bèta is nog niet ondertekend. Toont Windows „Uw pc is beveiligd door Windows”, klik dan op „Meer informatie” en daarna op „Toch uitvoeren”.' },
      { title: 'Verbind het toestel', text: 'Zet de tablet of telefoon op hetzelfde wifinetwerk als de pc, of sluit hem aan met een USB-C-kabel.' },
      { title: 'Scan de QR-code', text: 'Kies in Vitral of je het bureaublad uitbreidt of spiegelt, en scan de QR-code met het toestel. Het scherm opent in zijn browser.' },
      { title: 'Gebruik het als monitor', text: 'Windows ziet een extra monitor: sleep er vensters naartoe, en tik en typ op het toestel. Voeg op dezelfde manier meer toestellen toe.' },
    ],
    faq: [
      { q: 'Werkt het op Windows 10?', a: 'Ja. Vitral werkt op Windows 10 en Windows 11 op x86-64-pc’s, en een tablet of telefoon werkt op beide als tweede scherm.' },
      { q: 'Hoeveel monitoren kan ik toevoegen op Windows?', a: 'Met Vitral kunnen meerdere toestellen tegelijk monitor zijn van één Windows-pc, elk een eigen scherm. Hoeveel er vloeiend blijven, hangt af van de computer en de wifi.' },
      { q: 'Waarom waarschuwt Windows als ik Vitral open?', a: 'Deze bèta van Vitral is nog niet ondertekend, dus Windows herkent de uitgever niet. De code is open en elke download is te controleren met de gepubliceerde SHA-256.' },
    ],
  },
  linux: {
    nav: 'Tweede scherm op Linux',
    title: 'Tweede scherm voor Linux: GNOME, KDE Plasma, Sway, Hyprland',
    description:
      'Zo gebruik je een tablet, telefoon of laptop als tweede scherm voor Linux op GNOME, KDE Plasma, Sway of Hyprland, via wifi of USB-C. Gratis, open source.',
    h1: 'Een tablet of telefoon als tweede scherm op Linux',
    lead: 'Vitral voegt een tablet, telefoon of laptop toe als extra monitor van een Linux-bureaublad met GNOME, KDE Plasma, Sway, Hyprland of Raspberry Pi OS. Het draait in gebruikersruimte: zonder kernelmodule en zonder root.',
    steps: [
      { title: 'Installeer Vitral', text: 'Voer de installatie met één opdracht uit in een terminal, of download de .tar.gz, pak hem uit en start vitral. Het installeert alleen voor jouw gebruiker.' },
      { title: 'Controleer je bureaublad', text: 'GNOME, KDE Plasma, Sway en Hyprland op x86-64-pc’s werken, en Raspberry Pi OS op een Raspberry Pi 4 of 5.' },
      { title: 'Verbind het toestel', text: 'Zet de tablet of telefoon op hetzelfde wifinetwerk als de computer, of sluit hem aan met een USB-C-kabel.' },
      { title: 'Scan de QR-code', text: 'Open Vitral, kies uitbreiden of spiegelen en scan de QR-code met het toestel. Het scherm opent in zijn browser.' },
      { title: 'Zet er vensters op', text: 'Het toestel is een extra monitor van het bureaublad: verplaats er vensters naartoe zoals naar elke monitor, en tik en typ erop.' },
    ],
    faq: [
      { q: 'Werkt Vitral op Wayland?', a: 'Ja. Vitral werkt op GNOME, KDE Plasma, Sway en Hyprland onder Wayland: op GNOME neemt het het scherm op via PipeWire, op Sway en Hyprland via screencopy.' },
      { q: 'Heb ik root of een kernelmodule nodig?', a: 'Nee. Vitral draait alleen in gebruikersruimte, zonder kernelmodule en zonder root, en de installatie zet het in de mappen van je eigen gebruiker.' },
      { q: 'Kan een Raspberry Pi de computer of het scherm zijn?', a: 'Allebei. Een Raspberry Pi 4 of 5 met Raspberry Pi OS kan zijn bureaublad delen met Vitral, en een Raspberry Pi met Chromium kan het scherm zijn van een andere computer.' },
    ],
  },
  wireless: {
    nav: 'Draadloos tweede scherm',
    title: 'Draadloos tweede scherm via wifi of USB-C — Vitral',
    description:
      'Breid je pc-scherm uit of spiegel het naar tablet of telefoon via wifi, zonder kabels, of via USB-C voor een stabielere verbinding. Versleuteld en gratis.',
    h1: 'Een draadloos tweede scherm via wifi',
    lead: 'Vitral breidt het scherm van een Windows- of Linux-pc uit naar een tablet, telefoon of laptop, of spiegelt het, via het lokale wifinetwerk, zonder kabels en zonder iets op het toestel te installeren. Een USB-C-kabel is een optie voor een stabielere verbinding.',
    steps: [
      { title: 'Installeer Vitral op de pc', text: 'Op Windows 10 of 11, of op Linux met GNOME, KDE Plasma, Sway of Hyprland, met de installatie in één opdracht of de download.' },
      { title: 'Gebruik dezelfde wifi', text: 'Verbind de pc en het toestel met hetzelfde lokale netwerk. Het scherm gaat rechtstreeks tussen beide, versleuteld, nooit via een server.' },
      { title: 'Scan de QR-code', text: 'Scan met het toestel de QR-code die Vitral toont. Zijn browser opent het scherm, uitgebreid of gespiegeld.' },
      { title: 'Luister en tik', text: 'Het geluid van de pc speelt op het toestel, en je kunt erop tikken, scrollen en typen.' },
      { title: 'Of een USB-C-kabel', text: 'Voor een stabielere verbinding sluit je het toestel aan met een USB-C-kabel en zet je er USB-tethering aan: Vitral gebruikt dan de kabel, zonder wifi.' },
    ],
    faq: [
      { q: 'Is de draadloze verbinding veilig?', a: 'Ja. Vitral versleutelt de verbinding end-to-end met ML-KEM-768 en X25519, toestellen worden gekoppeld voordat ze verbinden, en een onversleutelde modus bestaat niet.' },
      { q: 'Waarom een USB-C-kabel in plaats van wifi?', a: 'Een USB-C-kabel is sneller en stabieler dan wifi: geen ander toestel deelt hem en er gaat niets verloren. Vitral herkent de kabel zelf en heeft er geen driver voor nodig.' },
      { q: 'Kan ik mijn scherm spiegelen in plaats van uitbreiden?', a: 'Ja. Met Vitral kan elk toestel een eigen scherm krijgen, dat het bureaublad uitbreidt, of een kopie van een scherm dat de pc al heeft.' },
    ],
  },
};

export default nl;
